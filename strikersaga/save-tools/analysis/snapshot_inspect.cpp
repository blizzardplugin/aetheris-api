#include "include/dart_api.h"
#include "vm/object.h"
#include "vm/object_store.h"
#include "vm/isolate.h"
#include "vm/thread.h"
#include "vm/heap/safepoint.h"
#include "vm/heap/heap.h"
#include "vm/visitor.h"
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <string>
#include <vector>

static std::string quote(const char* s) {
  std::string out = "\"";
  for (const unsigned char* c=(const unsigned char*)s; *c; ++c) {
    if (*c=='\"' || *c=='\\') {out+='\\';out+=*c;}
    else if (*c<32) {char b[8];snprintf(b,sizeof b,"\\u%04x",*c);out+=b;}
    else out+=*c;
  }
  return out+'\"';
}

class Codes : public dart::ObjectVisitor {
 public:
  std::vector<dart::CodePtr> values;
  void VisitObject(dart::ObjectPtr o) override {
    if(o->IsCode())values.push_back(dart::Code::RawCast(o));
  }
};

static std::string value(dart::ObjectPtr ptr, int depth=0) {
  auto& o=dart::Object::Handle(ptr);
  if(o.IsString())return quote(dart::String::Cast(o).ToCString());
  if(o.IsSmi())return std::to_string(dart::Smi::Cast(o).Value());
  if(o.IsNull())return "null";
  if(o.IsMap() && depth<4) {
    std::string s="{";dart::Map::Iterator it(dart::Map::Cast(o));int i=0;
    while(it.MoveNext() && i++<100) {
      if(i>1)s+=',';
      auto key=value(it.CurrentKey(),depth+1);
      if(key.empty() || key[0]!='\"')key=quote(key.c_str());
      s+=key+":"+value(it.CurrentValue(),depth+1);
    }
    return s+"}";
  }
  if(o.IsSet() && depth<4) {
    std::string s="[";dart::Set::Iterator it(dart::Set::Cast(o));int i=0;
    while(it.MoveNext() && i++<100) {if(i>1)s+=',';s+=value(it.CurrentKey(),depth+1);}
    return s+"]";
  }
  if(o.IsArray() && depth<3) {
    const auto& a=dart::Array::Cast(o);std::string s="[";
    for(int i=0;i<a.Length() && i<100;++i) {if(i)s+=',';s+=value(a.At(i),depth+1);}
    return s+"]";
  }
  if(o.IsInstance() && depth<2) {
    const auto& instance=dart::Instance::Cast(o);
    const auto& cls=dart::Class::Handle(instance.clazz());
    const auto& name=dart::String::Handle(cls.Name());
    if(strcmp(name.ToCString(),"FormatException")==0) {
      const auto* message=reinterpret_cast<const dart::ObjectPtr*>((uintptr_t)instance.ptr()-dart::kHeapObjectTag+8);
      return "{\"message\":"+value(*message,depth+1)+"}";
    }
  }
  return quote(o.ToCString());
}

int main(int argc,char** argv) {
  if(argc!=3){fprintf(stderr,"usage: snapshot_inspect App output-directory\n");return 2;}
  int fd=open(argv[1],O_RDONLY);struct stat st{};if(fd<0 || fstat(fd,&st))return 3;
  // Exact build only. Verify the SHA-256 in README before invoking this reader.
  if(st.st_size!=38709152){close(fd);fprintf(stderr,"unexpected App size\n");return 3;}
  auto* lib=(uint8_t*)mmap(nullptr,st.st_size,PROT_READ|PROT_WRITE,MAP_PRIVATE,fd,0);close(fd);
  if(lib==MAP_FAILED)return 4;
  // Verified offsets from this IPA's Mach-O _kDartSnapshot* symbols.
  char* flag_error=Dart_SetVMFlags(0,nullptr);
  if(flag_error){fprintf(stderr,"flags: %s\n",flag_error);return 5;}
  Dart_InitializeParams init{};init.version=DART_INITIALIZE_PARAMS_CURRENT_VERSION;
  char* err=Dart_Initialize(&init);if(err){fprintf(stderr,"initialize: %s\n",err);return 5;}
  Dart_IsolateFlags flags{};Dart_IsolateFlagsInitialize(&flags);
  auto iso=Dart_CreateIsolateGroup(nullptr,"offline-inspect",lib+0x145c000,lib+0x4000,
                                   &flags,nullptr,nullptr,&err);
  if(!iso){fprintf(stderr,"snapshot: %s\n",err);return 6;}
  Dart_EnterScope();
  auto* t=dart::Thread::Current();
  t->isolate_group()->safepoint_handler()->ExitSafepointUsingLock(t);
  std::string outdir=argv[2];
  const auto& pool=dart::ObjectPool::Handle(t->isolate_group()->object_store()->global_object_pool());
  std::ofstream pp(outdir+"/pool.jsonl");
  if(!pp){fprintf(stderr,"cannot create pool.jsonl\n");return 7;}
  for(intptr_t i=0;i<pool.Length();++i) {
    if(pool.TypeAt(i)!=dart::ObjectPool::EntryType::kTaggedObject)continue;
    pp<<"{\"offset\":"<<dart::ObjectPool::OffsetFromIndex(i)<<",\"value\":"<<value(pool.ObjectAt(i))<<"}\n";
  }
  pp.close();
  Codes codes;
  {dart::HeapIterationScope scope(t);scope.IterateOldObjects(&codes);}
  std::ofstream funcs(outdir+"/functions.jsonl");
  if(!funcs){fprintf(stderr,"cannot create functions.jsonl\n");return 7;}
  for(auto ptr:codes.values) {
    auto& c=dart::Code::Handle(ptr);auto& owner=dart::Object::Handle(c.owner());
    if(!owner.IsFunction())continue;
    auto& f=dart::Function::Cast(owner);
    auto& cls=dart::Class::Handle(f.Owner());auto& library=dart::Library::Handle(cls.library());
    auto& url=dart::String::Handle(library.url());
    funcs<<"{\"offset\":"<<(c.EntryPoint()-(uintptr_t)lib)<<",\"size\":"<<c.Size()
         <<",\"name\":"<<quote(f.QualifiedScrubbedNameCString())
         <<",\"library\":"<<quote(url.ToCString())<<"}\n";
  }
  funcs.close();
  fprintf(stderr,"pool=%ld code_objects=%zu\n",pool.Length(),codes.values.size());
  // No Dart function from the application has been invoked.
  // The process exits without running application shutdown hooks.
  _Exit(0);
}
