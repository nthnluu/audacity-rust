// Standalone C++ Reference Oracle for Audacity 3.7.9 screen/timeline geometry:
//   lib-screen-geometry/{NumberScale.h, ZoomInfo.cpp}
//   lib-time-frequency-selection/SelectedRegion.h

#include "mini_json.hpp"

#include "NumberScale.h"
#include "SelectedRegion.h"
#include "ZoomInfo.h"

#include <cmath>
#include <cstdint>
#include <iostream>
#include <string>
#include <vector>

static NumberScaleType parse_scale_type(const std::string& s) {
    if (s == "linear") return nstLinear;
    if (s == "log") return nstLogarithmic;
    if (s == "mel") return nstMel;
    if (s == "bark") return nstBark;
    if (s == "erb") return nstErb;
    if (s == "period") return nstPeriod;
    return nstNone;
}

static Json handle_case(const Json& req) {
    const std::string op = req.at("op").as_str();
    const Json& args = req.at("args");

    if (op == "zoom_time_to_pos") {
        ZoomInfo z(args.at("hpos").as_num(), args.at("zoom").as_num());
        int64_t origin = static_cast<int64_t>(args.at("origin").as_num());
        int64_t pos = z.TimeToPosition(args.at("time").as_num(), origin);
        return Json(Json::Object{{"ok", true}, {"result", std::to_string(pos)}});
    }

    if (op == "zoom_pos_to_time") {
        ZoomInfo z(args.at("hpos").as_num(), args.at("zoom").as_num());
        int64_t pos = static_cast<int64_t>(args.at("pos").as_num());
        int64_t origin = static_cast<int64_t>(args.at("origin").as_num());
        return Json(Json::Object{{"ok", true}, {"result", z.PositionToTime(pos, origin)}});
    }

    if (op == "zoom_by") {
        ZoomInfo z(args.at("hpos").as_num(), args.at("zoom").as_num());
        z.ZoomBy(args.at("multiplier").as_num());
        return Json(Json::Object{
            {"ok", true},
            {"result", Json::Object{
                {"zoom", z.GetZoom()},
                {"can_zoom_in", z.ZoomInAvailable()},
                {"can_zoom_out", z.ZoomOutAvailable()},
            }}
        });
    }

    if (op == "zoom_abs_offset") {
        ZoomInfo z(args.at("hpos").as_num(), args.at("zoom").as_num());
        return Json(Json::Object{{"ok", true}, {"result", z.GetAbsoluteOffset(args.at("offset").as_num())}});
    }

    if (op == "zoom_screen_end") {
        ZoomInfo z(args.at("hpos").as_num(), args.at("zoom").as_num());
        z.SetWidth(args.at("width").as_int());
        z.SetVRulerWidth(args.at("vruler_width").as_int());
        return Json(Json::Object{
            {"ok", true},
            {"result", Json::Object{
                {"left_offset", z.GetLeftOffset()},
                {"usable_width", z.GetTracksUsableWidth()},
                {"end_time", z.GetScreenEndTime()},
            }}
        });
    }

    if (op == "scale_pos_to_val") {
        NumberScale ns(
            parse_scale_type(args.at("scale").as_str()),
            static_cast<float>(args.at("v0").as_num()),
            static_cast<float>(args.at("v1").as_num())
        );
        if (args.has("reverse") && args.at("reverse").as_bool()) {
            ns = ns.Reversal();
        }
        const auto& positions = args.at("positions").as_arr();
        Json::Array out;
        out.reserve(positions.size());
        for (const auto& p : positions) {
            out.emplace_back(static_cast<double>(ns.PositionToValue(static_cast<float>(p.as_num()))));
        }
        return Json(Json::Object{{"ok", true}, {"result", Json(std::move(out))}});
    }

    if (op == "scale_val_to_pos") {
        NumberScale ns(
            parse_scale_type(args.at("scale").as_str()),
            static_cast<float>(args.at("v0").as_num()),
            static_cast<float>(args.at("v1").as_num())
        );
        if (args.has("reverse") && args.at("reverse").as_bool()) {
            ns = ns.Reversal();
        }
        const auto& values = args.at("values").as_arr();
        Json::Array out;
        out.reserve(values.size());
        for (const auto& v : values) {
            out.emplace_back(static_cast<double>(ns.ValueToPosition(static_cast<float>(v.as_num()))));
        }
        return Json(Json::Object{{"ok", true}, {"result", Json(std::move(out))}});
    }

    if (op == "scale_iterate") {
        NumberScale ns(
            parse_scale_type(args.at("scale").as_str()),
            static_cast<float>(args.at("v0").as_num()),
            static_cast<float>(args.at("v1").as_num())
        );
        int count = args.at("count").as_int();
        auto it = ns.begin(static_cast<float>(count));
        Json::Array out;
        out.reserve(static_cast<size_t>(count));
        for (int i = 0; i < count; ++i) {
            out.emplace_back(static_cast<double>(*it));
            ++it;
        }
        return Json(Json::Object{{"ok", true}, {"result", Json(std::move(out))}});
    }

    if (op == "selected_region_ops") {
        SelectedRegion r(args.at("t0").as_num(), args.at("t1").as_num());
        bool swapped_f = r.setFrequencies(args.at("f0").as_num(), args.at("f1").as_num());
        bool swapped_t = false;
        if (args.has("set_t0")) {
            swapped_t = r.setT0(args.at("set_t0").as_num(), args.at("may_swap").as_bool());
        } else if (args.has("set_t1")) {
            swapped_t = r.setT1(args.at("set_t1").as_num(), args.at("may_swap").as_bool());
        } else if (args.has("move")) {
            r.move(args.at("move").as_num());
        }
        return Json(Json::Object{
            {"ok", true},
            {"result", Json::Object{
                {"t0", r.t0()},
                {"t1", r.t1()},
                {"duration", r.duration()},
                {"is_point", r.isPoint()},
                {"f0", r.f0()},
                {"f1", r.f1()},
                {"fc", r.fc()},
                {"swapped_t", swapped_t},
                {"swapped_f", swapped_f},
            }}
        });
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
