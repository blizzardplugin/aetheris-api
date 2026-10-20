#include "../AssistCore.hpp"
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <string>

namespace {
int count=0;
void require(bool condition,const char *message) {
    ++count;
    if(!condition) { std::fprintf(stderr,"FAIL: %s\n",message); std::exit(1); }
}
bool near(double a,double b,double tolerance=1e-6) { return std::abs(a-b)<tolerance; }
struct Frame {
    int w,h; std::vector<std::uint8_t> data;
    Frame(int width=320,int height=180):w(width),h(height),data(std::size_t(w)*h*4,255) {
        for(int y=0;y<h;++y) for(int x=0;x<w;++x) pixel(x,y,25,80,30);
    }
    void pixel(int x,int y,int r,int g,int b) {
        auto i=(std::size_t(y)*w+x)*4;
        data[i]=r;data[i+1]=g;data[i+2]=b;data[i+3]=255;
    }
    void box(int x,int y,int width,int height,int r,int g,int b) {
        for(int j=y;j<y+height;++j) for(int i=x;i<x+width;++i) pixel(i,j,r,g,b);
    }
    void motif(int x,int y,int type) {
        for(int j=0;j<18;++j) for(int i=0;i<18;++i) {
            bool light=(((i/(type+2))+(j/(type+3)))%2)==0;
            pixel(x+i,y+j,light?240:10,light?230:10,light?245:10);
        }
    }
    ss::Image image() const { return {data.data(),w,h,std::size_t(w)*4}; }
};
void geometry() {
    ss::Similarity transform;
    require(ss::fitSimilarity({0,0},{100,0},{10,20},{160,20},transform),"camera similarity fits two landmarks");
    auto p=transform.apply({40,30}),inverse=transform.inverse(p);
    require(near(p.x,70)&&near(p.y,65),"camera scale and translation applied");
    require(near(inverse.x,40)&&near(inverse.y,30),"camera inverse recovers calibration coordinates");
    require(!ss::fitSimilarity({0,0},{1,0},{0,0},{1,0},transform),"close landmarks rejected");
    require(!ss::fitSimilarity({0,0},{100,0},{0,0},{1000,0},transform),"unreasonable zoom rejected");
    require(!ss::Rect{0,0,std::numeric_limits<double>::quiet_NaN(),5}.valid(),"nonfinite rectangle rejected");
}
void ballistics() {
    auto straight=ss::predict({0,0},{100,0},0,0,1);
    require(straight.size()>2&&near(straight.back().x,100,1e-4)&&near(straight.back().y,0),"constant-speed projection matches analytical result");
    auto drag=ss::predict({0,0},{100,0},1,0,1);
    require(near(drag.back().x,100*(1-std::exp(-1.)),1e-4),"linear drag matches analytical displacement");
    auto curve=ss::predict({0,0},{100,0},0,1,1);
    require(curve.back().y>30&&curve.back().x<100,"curve bends trajectory");
    require(ss::predict({0,0},{0,0},0,0,3).size()==1,"stationary ball does not invent movement");
    require(ss::predict({0,0},{1,0},0,0,999).size()<=92,"projection work capped");
    require(ss::predict({0,0},{std::numeric_limits<double>::infinity(),0},0,0,1).empty(),"invalid velocity rejected");
}
void motion() {
    ss::Motion motion;
    require(!motion.update({100,100},1,1000),"first observation has no inferred velocity");
    require(motion.update({110,100},1.1,1000),"second observation calculates movement");
    require(motion.velocity().x>60&&motion.velocity().x<100,"velocity filter smooths movement");
    require(!motion.update({200,100},2,1000)&&near(motion.velocity().x,0),"capture gap invalidates velocity");
    require(!motion.update({200,100},1,1000),"out-of-order timestamp rejected");
    motion.reset(); motion.update({0,0},3,100);
    require(!motion.update({1000,0},3.1,100)&&near(motion.velocity().x,0),"teleport cannot become a high-speed prediction");
}
void templates() {
    Frame frame; frame.motif(100,70,0);
    auto patch=ss::capturePatch(frame.image(),{100,70,18,18});
    require(patch.ready,"contrasting ball patch accepted");
    require(!ss::capturePatch(frame.image(),{0,0,18,18}).ready,"flat patch rejected");
    require(!ss::capturePatch(frame.image(),{-5,0,18,18}).ready,"out-of-bounds patch rejected");
    int budget=5000;
    auto match=ss::findPatch(frame.image(),patch,{85,55,50,50},1,budget);
    require(match.found&&ss::length(match.center-ss::Point{109,79})<2,"patch located in search area");
    require(budget>=0&&budget<5000,"matching respects and consumes candidate budget");
    Frame empty; budget=5000;
    require(!ss::findPatch(empty.image(),patch,{0,0,320,180},1,budget).found,"lost target is not a valid match");
    budget=0; require(!ss::findPatch(frame.image(),patch,{0,0,320,180},1,budget).found,"zero work budget fails closed");
}
void timing() {
    ss::TimingGate gate;
    require(!gate.update(1,10,20,40,1,0).pulse,"one frame cannot trigger action");
    auto enter=gate.update(1.1,25,20,40,1,0);
    require(enter.inZone&&enter.pulse,"entering green zone produces one pulse");
    require(!gate.update(1.2,30,20,40,1,0).pulse,"remaining in zone does not repeat action");
    gate.lose();
    require(!gate.update(1.3,30,20,40,1,0).pulse,"reacquisition requires two fresh samples");
    require(!gate.update(1.4,30,20,40,1,0).pulse,"cooldown survives temporary recognition loss");
    gate.lose();gate.update(2,30,20,40,1,0);
    require(!gate.update(2.1,30,20,40,1,0).pulse,"long recognition loss cannot rearm the same green interval");
    gate.update(2.2,50,20,40,1,0);
    require(gate.update(2.3,30,20,40,1,0).pulse,"new pass can trigger after observed exit and cooldown");
    require(!gate.update(2.4,30,20,40,.1,0).found,"uncertain cursor invalidates timing");
    ss::TimingGate predicted; predicted.update(1,0,20,40,1,.1);
    auto anticipated=predicted.update(1.1,15,20,40,1,.1);
    require(anticipated.predicted>20&&anticipated.inZone,"latency compensation anticipates cursor arrival");
}
void recommendations() {
    ss::Rect target{100,0,100,20};
    auto corner=ss::recommendTarget(target,ss::Mode::Shot,true,{110,10},{}, {150,150},200);
    require(corner.x>170,"shot recommendation selects space farther from goalkeeper");
    auto pass=ss::recommendTarget(target,ss::Mode::Pass,true,{140,10},{20,0},{140,110},200);
    require(pass.x>140&&pass.x<=200,"pass recommendation leads receiver within target area");
    require(near(ss::recommendTarget(target,ss::Mode::Shot,false,{}, {},{},0).x,150),"unknown goalkeeper yields manually calibrated center");
}
void integration() {
    Frame base; base.motif(30,20,0); base.motif(260,20,1); base.motif(140,120,2);
    ss::Calibration c; c.width=base.w;c.height=base.h;
    c.left=ss::capturePatch(base.image(),{30,20,18,18});
    c.right=ss::capturePatch(base.image(),{260,20,18,18});
    c.ball=ss::capturePatch(base.image(),{140,120,18,18}); c.target={90,35,140,20};
    ss::Engine engine; ss::Settings settings; settings.candidateBudget=18000;
    engine.configure(c,settings);
    auto first=engine.analyze(base.image(),1);
    require(first.state==ss::State::Tracking&&first.ballFound,"engine recognizes calibrated scene");
    Frame shifted; shifted.motif(40,25,0);shifted.motif(270,25,1);shifted.motif(150,125,2);
    auto next=engine.analyze(shifted.image(),1.1);
    require(next.ballFound,"engine tracks translated camera");
    require(ss::length(next.velocity)<20,"camera translation is not inferred as ball speed");
    auto preview=engine.analyze(shifted.image(),1.2,true,{0,20});
    require(preview.path.size()>2&&preview.path.back().y<preview.path.front().y,"pull-back gesture generates forward preview");
    Frame withoutBall; withoutBall.motif(40,25,0);withoutBall.motif(270,25,1);
    auto ballLost=engine.analyze(withoutBall.image(),1.25);
    require(ballLost.state==ss::State::BallLost&&ballLost.path.empty(),"losing only the ball clears the path while landmarks remain");
    Frame lost;
    auto unavailable=engine.analyze(lost.image(),1.3);
    require(!unavailable.ballFound&&unavailable.path.empty(),"lost references clear every prediction");
    Frame resized(180,320);
    auto rotation=engine.analyze(resized.image(),1.4);
    require(rotation.state==ss::State::SizeChanged&&rotation.path.empty(),"rotation requires recalibration");
    require(preview.candidates<=settings.candidateBudget,"whole-frame workload respects shared budget");
}
void meterIntegration() {
    Frame f; f.box(20,90,270,35,15,15,15); f.box(140,90,45,35,0,220,10);
    f.motif(120,94,1);
    ss::Calibration c; c.width=f.w;c.height=f.h;c.meter={20,90,270,35};
    c.cursor=ss::capturePatch(f.image(),{120,94,18,18});
    ss::Engine engine; ss::Settings settings; engine.configure(c,settings);
    auto first=engine.analyze(f.image(),1);
    require(first.meter.found&&!first.meter.inZone,"timing works independently of ball calibration");
    Frame g;g.box(20,90,270,35,15,15,15);g.box(140,90,45,35,0,220,10);g.motif(150,94,1);
    auto second=engine.analyze(g.image(),1.1);
    require(second.meter.found&&second.meter.inZone&&second.meter.pulse,"green region and moving cursor produce timing pulse");
    Frame noCursor;noCursor.box(20,90,270,35,15,15,15);noCursor.box(140,90,45,35,0,220,10);
    auto gone=engine.analyze(noCursor.image(),1.2);
    require(!gone.meter.found&&!gone.meter.pulse,"green color without a recognized cursor cannot trigger timing");
}
void verticalMeter() {
    Frame f(180,320);f.box(90,20,35,270,15,15,15);f.box(90,140,35,45,0,220,10);f.motif(94,120,1);
    ss::Calibration c;c.width=f.w;c.height=f.h;c.meter={90,20,35,270};
    c.cursor=ss::capturePatch(f.image(),{94,120,18,18});
    ss::Settings settings;settings.verticalMeter=true;
    ss::Engine engine;engine.configure(c,settings);
    require(engine.analyze(f.image(),1).meter.found,"vertical meter cursor recognized");
    Frame g(180,320);g.box(90,20,35,270,15,15,15);g.box(90,140,35,45,0,220,10);g.motif(94,150,1);
    require(engine.analyze(g.image(),1.1).meter.pulse,"vertical green-zone crossing triggers timing");
}
}
int main() {
    geometry();ballistics();motion();templates();timing();recommendations();integration();meterIntegration();verticalMeter();
    std::printf("PASS: %d assertions across 9 scenarios\n",count);
}
