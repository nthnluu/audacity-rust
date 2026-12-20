// Standalone C++ Reference Oracle for Audacity 3.7.9 Envelope & Track editing math.
// Verbatim Envelope::GetValuesRelative algorithm from libraries/lib-mixer/Envelope.cpp:989-1103.

#include "mini_json.hpp"

#include <algorithm>
#include <cmath>
#include <iostream>
#include <string>
#include <vector>

struct EnvPt {
    double t;
    double val;
};

struct RefEnvelope {
    bool db;
    double min_val;
    double max_val;
    double default_val;
    double offset;
    std::vector<EnvPt> pts;

    double clamp(double v) const { return std::max(min_val, std::min(max_val, v)); }

    void insert_or_replace(double when, double val) {
        double t = when - offset;
        val = clamp(val);
        auto it = std::lower_bound(pts.begin(), pts.end(), t,
            [](const EnvPt& p, double x) { return p.t < x; });
        if (it != pts.end() && it->t == t) {
            it->val = val;
        } else {
            pts.insert(it, EnvPt{t, val});
        }
    }

    double interp_val(int idx) const {
        double v = pts[static_cast<size_t>(idx)].val;
        return db ? std::log10(v) : v;
    }

    void binary_search(int& lo, int& hi, double t) const {
        lo = -1;
        hi = static_cast<int>(pts.size());
        while (hi > lo + 1) {
            int mid = (lo + hi) / 2;
            if (t < pts[static_cast<size_t>(mid)].t) hi = mid;
            else lo = mid;
        }
    }

    std::vector<double> get_values(int len, double t0, double tstep) const {
        std::vector<double> buf(static_cast<size_t>(len), 0.0);
        const int n = static_cast<int>(pts.size());
        const double epsilon = tstep / 2.0;
        double t = t0 - offset;
        double increment = 0.0;
        if (n > 1 && t <= pts[0].t && pts[0].t == pts[1].t)
            increment = epsilon;

        double tnext = 0.0;
        double vstep = 0.0;
        for (int b = 0; b < len; ++b) {
            if (n <= 0) {
                buf[static_cast<size_t>(b)] = default_val;
                t += tstep;
                continue;
            }
            double tplus = t + increment;
            if (tplus < pts[0].t) {
                buf[static_cast<size_t>(b)] = pts[0].val;
                t += tstep;
                continue;
            }
            if (tplus >= pts[static_cast<size_t>(n - 1)].t) {
                buf[static_cast<size_t>(b)] = pts[static_cast<size_t>(n - 1)].val;
                t += tstep;
                continue;
            }
            if (b == 0 || tplus >= tnext) {
                int lo = -1, hi = n;
                binary_search(lo, hi, tplus);
                double tprev = pts[static_cast<size_t>(lo)].t;
                tnext = pts[static_cast<size_t>(hi)].t;
                if (hi + 1 < n && tnext == pts[static_cast<size_t>(hi + 1)].t)
                    increment = epsilon;
                else
                    increment = 0.0;

                double vprev = interp_val(lo);
                double vnext = interp_val(hi);
                double dt = tnext - tprev;
                double to = t - tprev;
                double v = 0.0;
                if (dt > 0.0) {
                    v = (vprev * (dt - to) + vnext * to) / dt;
                    vstep = (vnext - vprev) * tstep / dt;
                } else {
                    v = vnext;
                    vstep = 0.0;
                }
                if (db) {
                    v = std::pow(10.0, v);
                    vstep = std::pow(10.0, vstep);
                }
                buf[static_cast<size_t>(b)] = v;
            } else {
                if (db) buf[static_cast<size_t>(b)] = buf[static_cast<size_t>(b - 1)] * vstep;
                else buf[static_cast<size_t>(b)] = buf[static_cast<size_t>(b - 1)] + vstep;
            }
            t += tstep;
        }
        return buf;
    }
};

static Json handle_case(const Json& req) {
    const std::string op = req.at("op").as_str();
    const Json& args = req.at("args");

    if (op == "envelope_get_values") {
        RefEnvelope env{
            args.at("exponential").as_bool(),
            args.at("min_val").as_num(),
            args.at("max_val").as_num(),
            args.at("default_val").as_num(),
            args.at("offset").as_num(),
            {}
        };
        for (const auto& pt : args.at("points").as_arr()) {
            env.insert_or_replace(pt.at("t").as_num(), pt.at("val").as_num());
        }
        auto vals = env.get_values(
            args.at("len").as_int(),
            args.at("t0").as_num(),
            args.at("tstep").as_num()
        );
        Json::Array out;
        out.reserve(vals.size());
        for (double v : vals) out.emplace_back(v);
        return Json(Json::Object{{"ok", true}, {"result", Json(std::move(out))}});
    }

    if (op == "wave_edit_ops") {
        // Applies deterministic sample-exact track editing ops on mono f32 buffer at sample_rate:
        // silence, delete, trim, paste
        std::vector<float> samples;
        for (const auto& x : args.at("samples").as_arr())
            samples.push_back(static_cast<float>(x.as_num()));
        double sr = args.at("sample_rate").as_num();
        std::string action = args.at("action").as_str();
        size_t s0 = static_cast<size_t>(std::max<long long>(0, std::llround(args.at("t0").as_num() * sr)));
        size_t s1 = static_cast<size_t>(std::max<long long>(0, std::llround(args.at("t1").as_num() * sr)));
        s0 = std::min(s0, samples.size());
        s1 = std::min(s1, samples.size());
        if (s1 < s0) std::swap(s0, s1);

        if (action == "silence") {
            for (size_t i = s0; i < s1; ++i) samples[i] = 0.0f;
        } else if (action == "delete") {
            samples.erase(samples.begin() + static_cast<ptrdiff_t>(s0), samples.begin() + static_cast<ptrdiff_t>(s1));
        } else if (action == "trim") {
            samples = std::vector<float>(samples.begin() + static_cast<ptrdiff_t>(s0), samples.begin() + static_cast<ptrdiff_t>(s1));
        } else if (action == "paste") {
            std::vector<float> clip;
            for (const auto& x : args.at("paste_samples").as_arr())
                clip.push_back(static_cast<float>(x.as_num()));
            samples.erase(samples.begin() + static_cast<ptrdiff_t>(s0), samples.begin() + static_cast<ptrdiff_t>(s1));
            samples.insert(samples.begin() + static_cast<ptrdiff_t>(s0), clip.begin(), clip.end());
        }

        Json::Array out;
        out.reserve(samples.size());
        for (float x : samples) out.emplace_back(static_cast<double>(x));
        return Json(Json::Object{{"ok", true}, {"result", Json(std::move(out))}});
    }

    return Json(Json::Object{{"ok", false}, {"error", "unknown_op:" + op}});
}

int main() {
    std::ios::sync_with_stdio(false);
    std::cin.tie(nullptr);
    std::string line;
    while (std::getline(std::cin, line)) {
        if (line.empty()) continue;
        try {
            Json req = Json::parse(line);
            Json resp = handle_case(req);
            std::cout << resp.dump() << "\n";
        } catch (const std::exception& e) {
            Json err(Json::Object{{"ok", false}, {"error", std::string("exception:") + e.what()}});
            std::cout << err.dump() << "\n";
        }
    }
    return 0;
}
