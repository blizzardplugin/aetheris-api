#pragma once
#include <array>
#include <cstddef>
#include <cstdint>
#include <vector>

namespace ss {
struct Point { double x = 0, y = 0; };
Point operator+(Point a, Point b);
Point operator-(Point a, Point b);
Point operator*(Point a, double k);
double length(Point p);
struct Rect {
    double x = 0, y = 0, w = 0, h = 0;
    bool valid() const;
    Point center() const;
};
struct Image {
    const std::uint8_t *rgba = nullptr;
    int width = 0, height = 0;
    std::size_t stride = 0;
    bool valid() const;
};
struct Patch {
    static constexpr int side = 7;
    std::array<float, side * side * 3> rgb{};
    double width = 0, height = 0;
    Point original{};
    bool ready = false;
};
Patch capturePatch(Image image, Rect selection);
struct Match { Point center{}; double score = 0; bool found = false; };
// Budget is shared across all objects in a frame, including fine refinement.
Match findPatch(Image image, const Patch &patch, Rect region,
                double scale, int &budget);
struct Similarity {
    double a = 1, b = 0; Point offset{};
    Point apply(Point p) const;
    Point inverse(Point p) const;
    double scale() const;
};
bool fitSimilarity(Point baseA, Point baseB, Point nowA, Point nowB, Similarity &out);
class Motion {
    bool ready_ = false;
    Point previous_{}, velocity_{};
    double time_ = 0;
public:
    void reset();
    bool update(Point point, double time, double maximumSpeed);
    Point velocity() const { return velocity_; }
};
enum class Mode { Shot, FreeKick, Pass, Corner, Header };
struct Settings {
    Mode mode = Mode::Shot;
    bool aim = true, trajectory = true, timing = true, actor = true;
    bool verticalMeter = false;
    double drag = 0.8, curve = 0, dragToSpeed = 5;
    double latency = 0.035;
    double horizon = 1.5;
    int candidateBudget = 12000;
};
// This is a calibrated display-space estimate, not the game's recovered physics.
std::vector<Point> predict(Point p, Point velocity, double drag, double curve,
                           double horizon);
Point recommendTarget(Rect target, Mode mode, bool actorFound, Point actor,
                      Point actorVelocity, Point ball, double expectedSpeed);
struct Calibration {
    int width = 0, height = 0;
    Patch ball{}, left{}, right{}, actor{}, cursor{};
    Rect target{}, meter{};
    bool aimReady() const;
    bool timingReady() const;
};
struct Meter {
    bool found = false;
    double start = 0, end = 0, position = 0, predicted = 0;
    bool inZone = false, pulse = false;
    Rect area{};
};
class TimingGate {
    double lastFire_ = -100, previousTime_ = 0, previousPosition_ = 0;
    double speed_ = 0;
    int validFrames_ = 0;
    bool latched_ = false;
public:
    void lose();
    Meter update(double time, double position, double start, double end,
                 double confidence, double latency);
};
enum class State { Uncalibrated, SizeChanged, ReferencesLost, BallLost, Tracking };
struct Result {
    State state = State::Uncalibrated;
    bool ballFound = false, actorFound = false;
    Point ball{}, actor{}, target{};
    Point velocity{};
    double confidence = 0;
    Similarity camera{};
    std::vector<Point> path;
    Meter meter{};
    double timestamp = 0;
    int candidates = 0;
};
class Engine {
    Calibration calibration_{};
    Settings settings_{};
    Similarity camera_{};
    Motion ballMotion_, actorMotion_;
    TimingGate timing_;
    Point lastBall_{}, lastActor_{};
    bool hadBall_ = false, hadActor_ = false;
    double previousTime_ = -1;
public:
    void configure(Calibration calibration, Settings settings);
    // Drag is an optional pull-back vector in calibration pixels.
    Result analyze(Image image, double time, bool aiming = false, Point drag = {});
};
} // namespace ss
