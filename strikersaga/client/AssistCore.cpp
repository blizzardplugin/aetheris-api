#include "AssistCore.hpp"
#include <algorithm>
#include <cmath>
#include <limits>

namespace ss {
namespace {
bool finite(Point p) { return std::isfinite(p.x) && std::isfinite(p.y); }
Rect clip(Rect r, Image i) {
    const double x = std::clamp(r.x, 0., double(i.width));
    const double y = std::clamp(r.y, 0., double(i.height));
    return {x, y, std::max(0., std::min(r.x + r.w, double(i.width)) - x),
            std::max(0., std::min(r.y + r.h, double(i.height)) - y)};
}
double luminance(float r, float g, float b) { return .2126*r + .7152*g + .0722*b; }
// Sampling preserves RGB as well as edge contrast, rejecting flat backgrounds.
Patch sample(Image im, Rect r) {
    Patch p; p.width = r.w; p.height = r.h; p.original = r.center();
    double sum = 0, sum2 = 0;
    for (int y = 0; y < Patch::side; ++y) for (int x = 0; x < Patch::side; ++x) {
        int ix = std::clamp(int(r.x + (x + .5)*r.w/Patch::side), 0, im.width-1);
        int iy = std::clamp(int(r.y + (y + .5)*r.h/Patch::side), 0, im.height-1);
        const auto *pixel = im.rgba + std::size_t(iy)*im.stride + std::size_t(ix)*4;
        const int n = (y*Patch::side+x)*3;
        for (int c = 0; c < 3; ++c) p.rgb[n+c] = pixel[c]/255.f;
        double v = luminance(p.rgb[n], p.rgb[n+1], p.rgb[n+2]);
        sum += v; sum2 += v*v;
    }
    constexpr double count = Patch::side*Patch::side;
    p.ready = sum2/count - (sum/count)*(sum/count) > .002;
    return p;
}
double similarity(const Patch &a, const Patch &b) {
    if (!b.ready) return 0;
    double sa=0, sb=0, aa=0, bb=0, ab=0, color=0;
    constexpr int count = Patch::side*Patch::side;
    for (int i=0; i<count; ++i) {
        const int j=i*3;
        double va=luminance(a.rgb[j],a.rgb[j+1],a.rgb[j+2]);
        double vb=luminance(b.rgb[j],b.rgb[j+1],b.rgb[j+2]);
        sa+=va; sb+=vb; aa+=va*va; bb+=vb*vb; ab+=va*vb;
        for (int c=0;c<3;++c) color+=std::abs(a.rgb[j+c]-b.rgb[j+c]);
    }
    double denom=std::sqrt(std::max(0.,(aa-sa*sa/count)*(bb-sb*sb/count)));
    if (denom<1e-6) return 0;
    return .8*std::max(0.,(ab-sa*sb/count)/denom)+.2*(1-color/(count*3));
}
Rect around(Point p, double radius) { return {p.x-radius,p.y-radius,2*radius,2*radius}; }
bool green(const std::uint8_t *p) {
    return p[1]>85 && p[1]>p[0]*1.28 && p[1]>p[2]*1.12 && int(p[1])-p[0]>30;
}
Meter detectMeter(Image im, const Calibration &c, const Settings &s,
                  double time, int &budget, TimingGate &gate) {
    Meter empty;
    Rect r=clip(c.meter,im);
    if (!r.valid()) { gate.lose(); return empty; }
    const int count=int(s.verticalMeter?r.h:r.w);
    const int cross=int(s.verticalMeter?r.w:r.h);
    // The timing cursor has a one-dimensional path. Search along that path,
    // avoiding the aliasing and cost of a general two-dimensional scan.
    Match cursor;
    int remaining=std::min(budget,2200),initial=remaining;
    for(int offset:{0,-1,1,-2,2}) {
        for(int axis=0;axis<count && remaining>0;++axis) {
            Point center=s.verticalMeter?Point{c.cursor.original.x+offset,r.y+axis}:
                                         Point{r.x+axis,c.cursor.original.y+offset};
            Rect candidate{std::round(center.x-c.cursor.width/2),std::round(center.y-c.cursor.height/2),c.cursor.width,c.cursor.height};
            if(candidate.x<r.x || candidate.y<r.y || candidate.x+candidate.w>r.x+r.w || candidate.y+candidate.h>r.y+r.h) continue;
            --remaining;
            double score=similarity(c.cursor,sample(im,candidate));
            if(score>cursor.score) cursor={candidate.center(),score,false};
            if(cursor.score>=.995) break;
        }
        if(cursor.score>=.995) break;
    }
    budget-=initial-remaining;
    cursor.found=cursor.score>=.84;
    if(!cursor.found) { gate.lose(); return empty; }
    const double axisOrigin=s.verticalMeter?r.y:r.x;
    const double cursorAxis=(s.verticalMeter?cursor.center.y:cursor.center.x)-axisOrigin;
    const double cursorSize=s.verticalMeter?c.cursor.height:c.cursor.width;
    int bestStart=-1,bestEnd=-1,run=-1;
    for(int axis=0;axis<=count;++axis) {
        int hits=0;
        if(axis<count) for(int j=0;j<cross;++j) {
            int x=int(r.x)+(s.verticalMeter?j:axis);
            int y=int(r.y)+(s.verticalMeter?axis:j);
            if(green(im.rgba+std::size_t(y)*im.stride+std::size_t(x)*4)) ++hits;
        }
        bool active=axis<count && hits>=std::max(2,int(cross*.15));
        if(active && run<0) run=axis;
        if(!active && run>=0) {
            bool cursorOcclusion=bestEnd>=0 && run-bestEnd<=cursorSize+2 &&
                bestEnd>=cursorAxis-cursorSize/2-2 && run<=cursorAxis+cursorSize/2+2;
            if(cursorOcclusion) bestEnd=axis;
            else if(axis-run>bestEnd-bestStart) { bestStart=run; bestEnd=axis; }
            run=-1;
        }
    }
    if(bestStart<0 || bestEnd-bestStart<3 || bestEnd-bestStart>count*.8) {
        gate.lose(); return empty;
    }
    double origin=s.verticalMeter?r.y:r.x;
    double position=s.verticalMeter?cursor.center.y:cursor.center.x;
    Meter out=gate.update(time,position,origin+bestStart,origin+bestEnd,
                          cursor.score,s.latency);
    out.area=r;
    return out;
}
} // namespace
Point operator+(Point a, Point b) { return {a.x+b.x,a.y+b.y}; }
Point operator-(Point a, Point b) { return {a.x-b.x,a.y-b.y}; }
Point operator*(Point a, double k) { return {a.x*k,a.y*k}; }
double length(Point p) { return std::hypot(p.x,p.y); }
bool Rect::valid() const { return finite({x,y}) && finite({w,h}) && w>=3 && h>=3; }
Point Rect::center() const { return {x+w/2,y+h/2}; }
bool Image::valid() const {
    return rgba && width>=8 && height>=8 && width<=4096 && height<=4096 &&
           stride>=std::size_t(width)*4 && stride<=std::size_t(width)*4+65536;
}
Patch capturePatch(Image im, Rect r) {
    if(!im.valid() || !r.valid()) return {};
    auto clipped=clip(r,im);
    if(clipped.w<r.w-.1 || clipped.h<r.h-.1 || r.w>160 || r.h>160) return {};
    return sample(im,r);
}
Match findPatch(Image im,const Patch &p,Rect region,double scale,int &budget) {
    Match best;
    if(!im.valid() || !p.ready || budget<=0 || !std::isfinite(scale) || scale<.25 || scale>4) return best;
    Point preferred=region.center();
    region=clip(region,im);
    if(!region.valid()) return best;
    // Bound candidate work; reserving a fraction for one-pixel refinement avoids
    // losing a small ball between coarse sampling positions.
    int quota=budget;
    Rect seed{std::round(preferred.x-p.width*scale/2),std::round(preferred.y-p.height*scale/2),p.width*scale,p.height*scale};
    if(seed.x>=region.x && seed.y>=region.y && seed.x+seed.w<=region.x+region.w && seed.y+seed.h<=region.y+region.h) {
        --budget;
        best={seed.center(),similarity(p,sample(im,seed)),false};
        if(best.score>=.995) { best.found=true; return best; }
    }
    // Frame-to-frame motion is usually small. Search the prior neighborhood at
    // pixel resolution before a coarse scan can lock onto a periodic texture.
    for(int row=0;row<=24 && budget>quota/2;++row) for(int col=0;col<=24 && budget>quota/2;++col) {
        int dy=row%2?-(row+1)/2:row/2,dx=col%2?-(col+1)/2:col/2;
        Rect r{std::round(preferred.x+dx-p.width*scale/2),std::round(preferred.y+dy-p.height*scale/2),p.width*scale,p.height*scale};
        if(r.x<region.x || r.y<region.y || r.x+r.w>region.x+region.w || r.y+r.h>region.y+region.h) continue;
        --budget;
        double score=similarity(p,sample(im,r));
        if(score>best.score) best={r.center(),score,false};
        if(best.score>=.995) { best.found=true; return best; }
    }
    double area=region.w*region.h;
    const int reserve=std::min(1500,quota/2);
    int step=std::max(2,int(std::ceil(std::sqrt(area*3/std::max(1,quota-reserve)))));
    for(double factor:{1.,.9,1.1}) {
        double w=p.width*scale*factor,h=p.height*scale*factor;
        if(w<4 || h<4 || w>160 || h>160) continue;
        for(double y=region.y;y+h<=region.y+region.h && budget>reserve;y+=step)
            for(double x=region.x;x+w<=region.x+region.w && budget>reserve;x+=step) {
                --budget;
                double score=similarity(p,sample(im,{x,y,w,h}));
                if(score>best.score) best={{x+w/2,y+h/2},score,false};
            }
    }
    if(best.score>0) {
        const Point center=best.center;
        const int radius=std::min(10,step+2);
        for(double factor:{1.,.9,1.1}) {
            double w=p.width*scale*factor,h=p.height*scale*factor;
            for(int row=0;row<=radius*2 && budget>0;++row) for(int col=0;col<=radius*2 && budget>0;++col) {
                const int dy=row%2?-(row+1)/2:row/2,dx=col%2?-(col+1)/2:col/2;
                Rect r{std::round(center.x+dx-w/2),std::round(center.y+dy-h/2),w,h};
                if(r.x<region.x || r.y<region.y || r.x+w>region.x+region.w || r.y+h>region.y+region.h) continue;
                --budget;
                double score=similarity(p,sample(im,r));
                if(score>best.score) best={r.center(),score,false};
                if(best.score>=.995) { best.found=true; return best; }
            }
        }
    }
    best.found=best.score>=.84;
    return best;
}
Point Similarity::apply(Point p) const { return {a*p.x-b*p.y+offset.x,b*p.x+a*p.y+offset.y}; }
Point Similarity::inverse(Point p) const {
    p=p-offset; double d=a*a+b*b;
    if(d<1e-12) return {};
    return {(a*p.x+b*p.y)/d,(-b*p.x+a*p.y)/d};
}
double Similarity::scale() const { return std::hypot(a,b); }
bool fitSimilarity(Point ba,Point bb,Point na,Point nb,Similarity &out) {
    if(!finite(ba)||!finite(bb)||!finite(na)||!finite(nb)) return false;
    Point u=bb-ba,v=nb-na; double d=u.x*u.x+u.y*u.y;
    if(d<400 || length(v)<20) return false;
    Similarity candidate;
    candidate.a=(u.x*v.x+u.y*v.y)/d;
    candidate.b=(u.x*v.y-u.y*v.x)/d;
    if(candidate.scale()<.5 || candidate.scale()>2) return false;
    candidate.offset=na-candidate.apply(ba);
    out=candidate; return true;
}
void Motion::reset() { ready_=false; velocity_={}; }
bool Motion::update(Point p,double t,double maximumSpeed) {
    if(!finite(p)||!std::isfinite(t)||!std::isfinite(maximumSpeed)||maximumSpeed<=0) { reset(); return false; }
    if(!ready_) { ready_=true; previous_=p; time_=t; velocity_={}; return false; }
    double dt=t-time_; Point delta=p-previous_;
    previous_=p; time_=t;
    if(dt<=.001 || dt>.25 || length(delta)/dt>maximumSpeed) { velocity_={}; return false; }
    double alpha=1-std::exp(-dt/.09);
    velocity_=velocity_*(1-alpha)+delta*(alpha/dt); return true;
}
std::vector<Point> predict(Point p,Point v,double drag,double curve,double horizon) {
    std::vector<Point> out;
    if(!finite(p)||!finite(v)||!std::isfinite(drag)||!std::isfinite(curve)||!std::isfinite(horizon)) return out;
    drag=std::clamp(drag,0.,8.); curve=std::clamp(curve,-4.,4.); horizon=std::clamp(horizon,0.,3.);
    out.reserve(92); out.push_back(p);
    double time=0;
    while(time<horizon && out.size()<92 && length(v)>1) {
        double dt=std::min(1./30,horizon-time);
        double attenuation=std::exp(-drag*dt);
        double travel=drag>1e-8?(1-attenuation)/drag:dt;
        p=p+v*travel;
        double angle=curve*dt,c=std::cos(angle),s=std::sin(angle);
        v={attenuation*(c*v.x-s*v.y),attenuation*(s*v.x+c*v.y)};
        if(!finite(p)) return {};
        out.push_back(p); time+=dt;
    }
    return out;
}
Point recommendTarget(Rect r,Mode mode,bool actorFound,Point actor,
                      Point actorVelocity,Point ball,double speed) {
    if(!r.valid()) return ball;
    if(!actorFound || !finite(actor)||!finite(actorVelocity)) return r.center();
    if(mode==Mode::Pass || mode==Mode::Corner) {
        double time=std::clamp(length(actor-ball)/std::max(1.,speed),0.,.7);
        Point lead=actor+actorVelocity*time;
        return {std::clamp(lead.x,r.x,r.x+r.w),std::clamp(lead.y,r.y,r.y+r.h)};
    }
    Point left{r.x+r.w*.17,r.y+r.h*.5},right{r.x+r.w*.83,r.y+r.h*.5};
    return length(actor-left)>length(actor-right)?left:right;
}
bool Calibration::aimReady() const { return width>0&&height>0&&ball.ready&&left.ready&&right.ready&&target.valid(); }
bool Calibration::timingReady() const { return width>0&&height>0&&cursor.ready&&meter.valid(); }
// Preserve the latch across occlusion: reacquiring the same green interval must
// not fire again just because recognition was temporarily unavailable.
void TimingGate::lose() { validFrames_=0; previousTime_=0; speed_=0; }
Meter TimingGate::update(double t,double p,double start,double end,double confidence,double latency) {
    Meter out;
    if(!std::isfinite(t)||!std::isfinite(p)||!std::isfinite(start)||!std::isfinite(end)||
       !std::isfinite(confidence)||!std::isfinite(latency)||confidence<.84||end-start<3) { lose(); return out; }
    double dt=t-previousTime_;
    if(validFrames_>0 && dt>.001 && dt<=.25) {
        double observed=(p-previousPosition_)/dt;
        speed_=std::abs(observed)<3000?speed_*.35+observed*.65:0;
    } else { validFrames_=0; speed_=0; }
    ++validFrames_; previousTime_=t; previousPosition_=p;
    out.found=true; out.start=start; out.end=end; out.position=p;
    out.predicted=p+speed_*std::clamp(latency,0.,.15);
    double margin=std::min(2.,(end-start)*.1);
    out.inZone=validFrames_>=2 && out.predicted>=start+margin && out.predicted<=end-margin;
    if(validFrames_>=2 && (out.predicted<start-4 || out.predicted>end+4)) latched_=false;
    if(out.inZone && !latched_ && t-lastFire_>=.5) {
        out.pulse=true; latched_=true; lastFire_=t;
    }
    return out;
}
void Engine::configure(Calibration c,Settings s) {
    calibration_=c; settings_=s; camera_={}; ballMotion_.reset(); actorMotion_.reset();
    timing_=TimingGate{}; hadBall_=hadActor_=false; previousTime_=-1;
}
Result Engine::analyze(Image im,double time,bool aiming,Point drag) {
    Result out; out.timestamp=time;
    if(!im.valid()||!std::isfinite(time)) return out;
    if(calibration_.width==0 || calibration_.height==0) return out;
    if(im.width!=calibration_.width || im.height!=calibration_.height) {
        out.state=State::SizeChanged; ballMotion_.reset(); actorMotion_.reset(); timing_.lose(); return out;
    }
    if(previousTime_>=0 && (time<=previousTime_ || time-previousTime_>.25)) {
        ballMotion_.reset(); actorMotion_.reset(); timing_.lose(); hadBall_=hadActor_=false;
    }
    previousTime_=time;
    int initial=std::clamp(settings_.candidateBudget,1000,30000), budget=initial;
    if(settings_.timing && calibration_.timingReady()) out.meter=detectMeter(im,calibration_,settings_,time,budget,timing_);
    if(!calibration_.aimReady() || (!settings_.aim && !settings_.trajectory && !settings_.actor)) {
        out.candidates=initial-budget; return out;
    }
    const double diagonal=std::hypot(im.width,im.height),radius=diagonal*.18;
    auto matchWithQuota=[&](const Patch &p,Rect region,double scale,int quota) {
        int available=std::min(quota,budget),remaining=available;
        auto match=findPatch(im,p,region,scale,remaining); budget-=available-remaining; return match;
    };
    auto left=matchWithQuota(calibration_.left,around(camera_.apply(calibration_.left.original),radius),camera_.scale(),2500);
    auto right=matchWithQuota(calibration_.right,around(camera_.apply(calibration_.right.original),radius),camera_.scale(),2500);
    Similarity next;
    if(!left.found || !right.found || !fitSimilarity(calibration_.left.original,calibration_.right.original,left.center,right.center,next)) {
        ballMotion_.reset(); actorMotion_.reset(); hadBall_=hadActor_=false;
        out.state=State::ReferencesLost; out.candidates=initial-budget; return out;
    }
    camera_=next; out.camera=camera_;
    Rect whole{0,0,double(im.width),double(im.height)};
    Rect ballArea=hadBall_?around(camera_.apply(lastBall_),diagonal*.22):whole;
    auto ball=matchWithQuota(calibration_.ball,ballArea,camera_.scale(),4000);
    if(!ball.found) {
        ballMotion_.reset(); hadBall_=false; out.state=State::BallLost; out.candidates=initial-budget; return out;
    }
    Point bp=camera_.inverse(ball.center);
    bool motionReady=ballMotion_.update(bp,time,diagonal*4);
    hadBall_=true; lastBall_=bp;
    out.ballFound=true; out.ball=ball.center; out.confidence=ball.score; out.state=State::Tracking;
    Point actor{},actorVelocity{};
    if(settings_.actor && calibration_.actor.ready) {
        Rect actorArea=hadActor_?around(camera_.apply(lastActor_),diagonal*.18):whole;
        auto match=matchWithQuota(calibration_.actor,actorArea,camera_.scale(),2800);
        if(match.found) {
            actor=camera_.inverse(match.center); actorMotion_.update(actor,time,diagonal*3);
            actorVelocity=actorMotion_.velocity(); lastActor_=actor; hadActor_=true;
            out.actorFound=true; out.actor=match.center;
        } else { hadActor_=false; actorMotion_.reset(); }
    }
    Point velocity=ballMotion_.velocity();
    if(aiming && finite(drag)) velocity=drag*(-std::clamp(settings_.dragToSpeed,.1,20.));
    out.velocity=velocity;
    out.target=camera_.apply(recommendTarget(calibration_.target,settings_.mode,out.actorFound,
                          actor,actorVelocity,bp,std::max(length(velocity),diagonal*.5)));
    if(settings_.trajectory && (motionReady || aiming)) {
        auto path=predict(bp,velocity,settings_.drag,settings_.curve,settings_.horizon);
        out.path.reserve(path.size());
        for(Point p:path) out.path.push_back(camera_.apply(p));
    }
    out.candidates=initial-budget;
    return out;
}
} // namespace ss
