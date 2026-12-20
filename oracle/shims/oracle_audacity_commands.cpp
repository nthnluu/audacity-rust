// Standalone C++ Reference Oracle for Audacity 3.7.9 Command Bus & Macro Engine.
// Follows CommandBuilder.cpp / ShuttleCli macro syntax and WaveTrack editing semantics.

#include "mini_json.hpp"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstdlib>
#include <iostream>
#include <map>
#include <string>
#include <vector>

static constexpr double kPi = 3.14159265358979323846;

struct ParsedCommand {
    std::string name;
    std::map<std::string, std::string> params;
    bool valid = false;
};

static std::string trim(const std::string& s) {
    size_t a = 0;
    while (a < s.size() && std::isspace(static_cast<unsigned char>(s[a]))) ++a;
    size_t b = s.size();
    while (b > a && std::isspace(static_cast<unsigned char>(s[b - 1]))) --b;
    return s.substr(a, b - a);
}

// Mirrors Audacity CommandBuilder / ShuttleCli parameter parsing:
//   CommandName: Key1="Value with spaces" Key2='single quoted' Key3=123.5
static ParsedCommand parse_macro_line(const std::string& raw) {
    ParsedCommand out;
    std::string line = trim(raw);
    if (line.empty() || line[0] == '#') {
        return out;
    }

    size_t colon = line.find(':');
    std::string param_str;
    if (colon != std::string::npos) {
        out.name = trim(line.substr(0, colon));
        param_str = line.substr(colon + 1);
    } else {
        size_t sp = 0;
        while (sp < line.size() && !std::isspace(static_cast<unsigned char>(line[sp]))) ++sp;
        out.name = line.substr(0, sp);
        param_str = (sp < line.size()) ? line.substr(sp) : "";
    }
    if (out.name.empty()) {
        return out;
    }
    out.valid = true;

    size_t i = 0;
    size_t n = param_str.size();
    while (i < n) {
        while (i < n && std::isspace(static_cast<unsigned char>(param_str[i]))) ++i;
        if (i >= n) break;
        size_t key_start = i;
        while (i < n && param_str[i] != '=' && !std::isspace(static_cast<unsigned char>(param_str[i]))) ++i;
        std::string key = param_str.substr(key_start, i - key_start);
        if (i >= n || param_str[i] != '=') {
            if (!key.empty()) out.params[key] = "";
            continue;
        }
        ++i; // skip '='
        std::string val;
        if (i < n && (param_str[i] == '"' || param_str[i] == '\'')) {
            char quote = param_str[i++];
            size_t val_start = i;
            while (i < n && param_str[i] != quote) ++i;
            val = param_str.substr(val_start, i - val_start);
            if (i < n && param_str[i] == quote) ++i;
        } else {
            size_t val_start = i;
            while (i < n && !std::isspace(static_cast<unsigned char>(param_str[i]))) ++i;
            val = param_str.substr(val_start, i - val_start);
        }
        if (!key.empty()) {
            out.params[key] = val;
        }
    }
    return out;
}

struct Track {
    std::string name;
    double sample_rate = 44100.0;
    float gain = 1.0f;
    float pan = 0.0f;
    bool muted = false;
    bool solo = false;
    std::vector<std::vector<float>> channels; // 1 = mono, 2 = stereo
};

struct LabelItem {
    double t0 = 0.0;
    double t1 = 0.0;
    std::string title;
};

struct Snapshot {
    std::vector<Track> tracks;
    std::vector<LabelItem> labels;
    double sel_t0 = 0.0;
    double sel_t1 = 0.0;
};

static double get_f64(const std::map<std::string, std::string>& m, const std::string& k, double def) {
    auto it = m.find(k);
    if (it == m.end() || it->second.empty()) return def;
    return std::strtod(it->second.c_str(), nullptr);
}

static int get_i32(const std::map<std::string, std::string>& m, const std::string& k, int def) {
    auto it = m.find(k);
    if (it == m.end() || it->second.empty()) return def;
    return static_cast<int>(std::strtol(it->second.c_str(), nullptr, 10));
}

static std::string get_str(const std::map<std::string, std::string>& m, const std::string& k, const std::string& def) {
    auto it = m.find(k);
    if (it == m.end()) return def;
    return it->second;
}

static std::vector<float> gen_tone(const std::string& wf, double freq, double amp, double sr, size_t n) {
    std::vector<float> out(n, 0.0f);
    for (size_t i = 0; i < n; ++i) {
        double phase = std::fmod(freq * static_cast<double>(i) / sr, 1.0);
        double v = 0.0;
        if (wf == "Square") {
            v = (phase < 0.5) ? 1.0 : -1.0;
        } else if (wf == "Sawtooth") {
            v = 2.0 * phase - 1.0;
        } else if (wf == "Triangle") {
            v = 4.0 * std::fabs(phase - 0.5) - 1.0;
        } else {
            v = std::sin(2.0 * kPi * freq * static_cast<double>(i) / sr);
        }
        out[i] = static_cast<float>(amp * v);
    }
    return out;
}

static std::vector<float> gen_chirp(double f0, double f1, double a0, double a1, double sr, size_t n) {
    std::vector<float> out(n, 0.0f);
    if (n == 0) return out;
    double phase = 0.0;
    for (size_t i = 0; i < n; ++i) {
        double frac = static_cast<double>(i) / static_cast<double>(n);
        double f = f0 + (f1 - f0) * frac;
        double a = a0 + (a1 - a0) * frac;
        out[i] = static_cast<float>(a * std::sin(phase));
        phase += 2.0 * kPi * f / sr;
    }
    return out;
}

static void audacity_pan(float gain, float pan, float& lg, float& rg) {
    float l = 1.0f, r = 1.0f;
    if (pan < 0.0f) r = pan + 1.0f;
    else if (pan > 0.0f) l = 1.0f - pan;
    lg = l * gain;
    rg = r * gain;
}

static void mix_stereo(const std::vector<Track>& tracks, std::vector<float>& out_l, std::vector<float>& out_r) {
    bool any_solo = false;
    for (const auto& t : tracks) if (t.solo) any_solo = true;
    size_t max_len = 0;
    for (const auto& t : tracks) {
        if (t.muted || (any_solo && !t.solo) || t.channels.empty()) continue;
        max_len = std::max(max_len, t.channels[0].size());
        if (t.channels.size() >= 2) max_len = std::max(max_len, t.channels[1].size());
    }
    out_l.assign(max_len, 0.0f);
    out_r.assign(max_len, 0.0f);
    for (const auto& t : tracks) {
        if (t.muted || (any_solo && !t.solo) || t.channels.empty()) continue;
        float lg = 1.0f, rg = 1.0f;
        audacity_pan(t.gain, t.pan, lg, rg);
        const auto& c0 = t.channels[0];
        const auto& c1 = (t.channels.size() >= 2) ? t.channels[1] : t.channels[0];
        for (size_t i = 0; i < c0.size(); ++i) out_l[i] += c0[i] * lg;
        for (size_t i = 0; i < c1.size(); ++i) out_r[i] += c1[i] * rg;
    }
}

static std::pair<size_t, size_t> selection_range(const Snapshot& st, size_t len, double sr) {
    if (st.sel_t1 <= st.sel_t0) {
        return {0, len};
    }
    size_t s0 = static_cast<size_t>(std::max<long long>(0, std::llround(st.sel_t0 * sr)));
    size_t s1 = static_cast<size_t>(std::max<long long>(0, std::llround(st.sel_t1 * sr)));
    s0 = std::min(s0, len);
    s1 = std::min(s1, len);
    if (s1 < s0) s1 = s0;
    return {s0, s1};
}

static Json f32_vec_to_json(const std::vector<float>& v) {
    Json::Array a;
    a.reserve(v.size());
    for (float x : v) a.emplace_back(static_cast<double>(x));
    return Json(std::move(a));
}

static Json handle_case(const Json& req) {
    const std::string op = req.at("op").as_str();
    const Json& args = req.at("args");

    if (op == "parse_macro_line") {
        auto parsed = parse_macro_line(args.at("line").as_str());
        Json::Object params_obj;
        for (const auto& kv : parsed.params) {
            params_obj[kv.first] = Json(kv.second);
        }
        return Json(Json::Object{
            {"ok", true},
            {"result", Json::Object{
                {"valid", parsed.valid},
                {"name", parsed.name},
                {"params", Json(std::move(params_obj))}
            }}
        });
    }

    if (op == "run_macro_session") {
        double sr = args.at("sample_rate").as_num();
        Snapshot state;
        std::vector<Snapshot> history;
        history.push_back(state);
        size_t hist_idx = 0;
        std::vector<std::vector<float>> clipboard;

        auto push_undo = [&]() {
            if (hist_idx + 1 < history.size()) {
                history.resize(hist_idx + 1);
            }
            history.push_back(state);
            hist_idx = history.size() - 1;
        };

        auto ensure_track = [&]() {
            if (state.tracks.empty()) {
                Track t;
                t.name = "Audio 1";
                t.sample_rate = sr;
                t.channels = {std::vector<float>{}};
                state.tracks.push_back(std::move(t));
            }
        };

        for (const auto& line_val : args.at("lines").as_arr()) {
            auto cmd = parse_macro_line(line_val.as_str());
            if (!cmd.valid) continue;

            if (cmd.name == "NewMonoTrack") {
                Track t;
                t.name = get_str(cmd.params, "Name", "Audio " + std::to_string(state.tracks.size() + 1));
                t.sample_rate = sr;
                t.channels = {std::vector<float>{}};
                state.tracks.push_back(std::move(t));
                push_undo();
            } else if (cmd.name == "NewStereoTrack") {
                Track t;
                t.name = get_str(cmd.params, "Name", "Stereo " + std::to_string(state.tracks.size() + 1));
                t.sample_rate = sr;
                t.channels = {std::vector<float>{}, std::vector<float>{}};
                state.tracks.push_back(std::move(t));
                push_undo();
            } else if (cmd.name == "RemoveTracks") {
                state.tracks.clear();
                push_undo();
            } else if (cmd.name == "Tone") {
                ensure_track();
                double freq = get_f64(cmd.params, "Frequency", 440.0);
                double amp = get_f64(cmd.params, "Amplitude", 0.8);
                double dur = get_f64(cmd.params, "Duration", 0.1);
                std::string wf = get_str(cmd.params, "Waveform", "Sine");
                size_t n = static_cast<size_t>(std::max<long long>(0, std::llround(dur * sr)));
                auto samples = gen_tone(wf, freq, amp, sr, n);
                Track& t = state.tracks.back();
                for (auto& ch : t.channels) ch = samples;
                push_undo();
            } else if (cmd.name == "Chirp") {
                ensure_track();
                double f0 = get_f64(cmd.params, "StartFreq", 440.0);
                double f1 = get_f64(cmd.params, "EndFreq", 1320.0);
                double a0 = get_f64(cmd.params, "StartAmp", 0.8);
                double a1 = get_f64(cmd.params, "EndAmp", 0.8);
                double dur = get_f64(cmd.params, "Duration", 0.1);
                size_t n = static_cast<size_t>(std::max<long long>(0, std::llround(dur * sr)));
                auto samples = gen_chirp(f0, f1, a0, a1, sr, n);
                Track& t = state.tracks.back();
                for (auto& ch : t.channels) ch = samples;
                push_undo();
            } else if (cmd.name == "Silence") {
                ensure_track();
                double dur = get_f64(cmd.params, "Duration", 0.05);
                size_t n = static_cast<size_t>(std::max<long long>(0, std::llround(dur * sr)));
                Track& t = state.tracks.back();
                for (auto& ch : t.channels) ch.assign(n, 0.0f);
                push_undo();
            } else if (cmd.name == "SelectTime") {
                double s0 = get_f64(cmd.params, "Start", 0.0);
                double s1 = get_f64(cmd.params, "End", 0.0);
                if (s1 < s0) std::swap(s0, s1);
                state.sel_t0 = std::max(0.0, s0);
                state.sel_t1 = std::max(state.sel_t0, s1);
            } else if (cmd.name == "SelectAll") {
                double max_t = 0.0;
                for (const auto& t : state.tracks) {
                    if (!t.channels.empty()) {
                        max_t = std::max(max_t, static_cast<double>(t.channels[0].size()) / t.sample_rate);
                    }
                }
                state.sel_t0 = 0.0;
                state.sel_t1 = max_t;
            } else if (cmd.name == "SelectNone") {
                state.sel_t0 = 0.0;
                state.sel_t1 = 0.0;
            } else if (cmd.name == "Amplify") {
                double db = get_f64(cmd.params, "Ratio", 0.0);
                float mult = static_cast<float>(std::pow(10.0, db / 20.0));
                for (auto& t : state.tracks) {
                    for (auto& ch : t.channels) {
                        auto [s0, s1] = selection_range(state, ch.size(), t.sample_rate);
                        for (size_t i = s0; i < s1; ++i) ch[i] *= mult;
                    }
                }
                push_undo();
            } else if (cmd.name == "Normalize") {
                double peak_db = get_f64(cmd.params, "PeakLevel", -1.0);
                bool rm_dc = get_i32(cmd.params, "RemoveDcOffset", 1) != 0;
                for (auto& t : state.tracks) {
                    for (auto& ch : t.channels) {
                        auto [s0, s1] = selection_range(state, ch.size(), t.sample_rate);
                        if (s1 <= s0) continue;
                        if (rm_dc) {
                            double sum = 0.0;
                            for (size_t i = s0; i < s1; ++i) sum += static_cast<double>(ch[i]);
                            double dc = sum / static_cast<double>(s1 - s0);
                            for (size_t i = s0; i < s1; ++i) ch[i] = static_cast<float>(static_cast<double>(ch[i]) - dc);
                        }
                        float peak = 0.0f;
                        for (size_t i = s0; i < s1; ++i) peak = std::max(peak, std::fabs(ch[i]));
                        if (peak > 0.0f) {
                            float target = static_cast<float>(std::pow(10.0, peak_db / 20.0));
                            float mult = target / peak;
                            for (size_t i = s0; i < s1; ++i) ch[i] *= mult;
                        }
                    }
                }
                push_undo();
            } else if (cmd.name == "FadeIn" || cmd.name == "FadeOut") {
                bool is_in = (cmd.name == "FadeIn");
                for (auto& t : state.tracks) {
                    for (auto& ch : t.channels) {
                        auto [s0, s1] = selection_range(state, ch.size(), t.sample_rate);
                        size_t len = s1 - s0;
                        float cnt = static_cast<float>(len);
                        for (size_t i = 0; i < len; ++i) {
                            if (is_in) ch[s0 + i] = (ch[s0 + i] * static_cast<float>(i)) / cnt;
                            else ch[s0 + i] = (ch[s0 + i] * static_cast<float>(len - 1 - i)) / cnt;
                        }
                    }
                }
                push_undo();
            } else if (cmd.name == "Invert") {
                for (auto& t : state.tracks) {
                    for (auto& ch : t.channels) {
                        auto [s0, s1] = selection_range(state, ch.size(), t.sample_rate);
                        for (size_t i = s0; i < s1; ++i) ch[i] = -ch[i];
                    }
                }
                push_undo();
            } else if (cmd.name == "Reverse") {
                for (auto& t : state.tracks) {
                    for (auto& ch : t.channels) {
                        auto [s0, s1] = selection_range(state, ch.size(), t.sample_rate);
                        std::reverse(ch.begin() + static_cast<std::ptrdiff_t>(s0), ch.begin() + static_cast<std::ptrdiff_t>(s1));
                    }
                }
                push_undo();
            } else if (cmd.name == "SilenceAudio") {
                for (auto& t : state.tracks) {
                    for (auto& ch : t.channels) {
                        auto [s0, s1] = selection_range(state, ch.size(), t.sample_rate);
                        for (size_t i = s0; i < s1; ++i) ch[i] = 0.0f;
                    }
                }
                push_undo();
            } else if (cmd.name == "Delete") {
                for (auto& t : state.tracks) {
                    for (auto& ch : t.channels) {
                        auto [s0, s1] = selection_range(state, ch.size(), t.sample_rate);
                        ch.erase(ch.begin() + static_cast<std::ptrdiff_t>(s0), ch.begin() + static_cast<std::ptrdiff_t>(s1));
                    }
                }
                state.sel_t1 = state.sel_t0;
                push_undo();
            } else if (cmd.name == "Trim") {
                for (auto& t : state.tracks) {
                    for (auto& ch : t.channels) {
                        auto [s0, s1] = selection_range(state, ch.size(), t.sample_rate);
                        std::vector<float> kept(ch.begin() + static_cast<std::ptrdiff_t>(s0), ch.begin() + static_cast<std::ptrdiff_t>(s1));
                        ch = std::move(kept);
                    }
                }
                state.sel_t1 = state.sel_t1 - state.sel_t0;
                state.sel_t0 = 0.0;
                push_undo();
            } else if (cmd.name == "Copy") {
                if (!state.tracks.empty()) {
                    clipboard.clear();
                    const auto& t = state.tracks.back();
                    for (const auto& ch : t.channels) {
                        auto [s0, s1] = selection_range(state, ch.size(), t.sample_rate);
                        clipboard.emplace_back(ch.begin() + static_cast<std::ptrdiff_t>(s0), ch.begin() + static_cast<std::ptrdiff_t>(s1));
                    }
                }
            } else if (cmd.name == "Cut") {
                if (!state.tracks.empty()) {
                    clipboard.clear();
                    auto& t = state.tracks.back();
                    for (auto& ch : t.channels) {
                        auto [s0, s1] = selection_range(state, ch.size(), t.sample_rate);
                        clipboard.emplace_back(ch.begin() + static_cast<std::ptrdiff_t>(s0), ch.begin() + static_cast<std::ptrdiff_t>(s1));
                        ch.erase(ch.begin() + static_cast<std::ptrdiff_t>(s0), ch.begin() + static_cast<std::ptrdiff_t>(s1));
                    }
                    state.sel_t1 = state.sel_t0;
                    push_undo();
                }
            } else if (cmd.name == "Paste") {
                if (!state.tracks.empty() && !clipboard.empty()) {
                    auto& t = state.tracks.back();
                    for (size_t c = 0; c < t.channels.size(); ++c) {
                        const auto& src = clipboard[std::min(c, clipboard.size() - 1)];
                        auto& ch = t.channels[c];
                        size_t pos = static_cast<size_t>(std::max<long long>(0, std::llround(state.sel_t0 * t.sample_rate)));
                        pos = std::min(pos, ch.size());
                        ch.insert(ch.begin() + static_cast<std::ptrdiff_t>(pos), src.begin(), src.end());
                    }
                    push_undo();
                }
            } else if (cmd.name == "Echo") {
                double delay_s = get_f64(cmd.params, "Delay", 0.01);
                float decay = static_cast<float>(get_f64(cmd.params, "Decay", 0.5));
                for (auto& t : state.tracks) {
                    size_t delay = static_cast<size_t>(std::max<long long>(1, std::llround(delay_s * t.sample_rate)));
                    for (auto& ch : t.channels) {
                        auto [s0, s1] = selection_range(state, ch.size(), t.sample_rate);
                        for (size_t i = s0 + delay; i < s1; ++i) {
                            ch[i] += ch[i - delay] * decay;
                        }
                    }
                }
                push_undo();
            } else if (cmd.name == "SetTrack") {
                if (!state.tracks.empty()) {
                    int idx = get_i32(cmd.params, "Track", static_cast<int>(state.tracks.size()) - 1);
                    if (idx >= 0 && idx < static_cast<int>(state.tracks.size())) {
                        Track& t = state.tracks[static_cast<size_t>(idx)];
                        if (cmd.params.count("Name")) t.name = cmd.params["Name"];
                        if (cmd.params.count("Mute")) t.muted = get_i32(cmd.params, "Mute", 0) != 0;
                        if (cmd.params.count("Solo")) t.solo = get_i32(cmd.params, "Solo", 0) != 0;
                        if (cmd.params.count("Gain")) t.gain = static_cast<float>(get_f64(cmd.params, "Gain", 1.0));
                        if (cmd.params.count("Pan")) t.pan = static_cast<float>(get_f64(cmd.params, "Pan", 0.0));
                        push_undo();
                    }
                }
            } else if (cmd.name == "AddLabel") {
                LabelItem lbl;
                lbl.t0 = get_f64(cmd.params, "Start", state.sel_t0);
                lbl.t1 = get_f64(cmd.params, "End", state.sel_t1);
                if (lbl.t1 < lbl.t0) std::swap(lbl.t0, lbl.t1);
                lbl.title = get_str(cmd.params, "Text", "");
                state.labels.push_back(std::move(lbl));
                push_undo();
            } else if (cmd.name == "MixAndRender") {
                std::vector<float> ml, mr;
                mix_stereo(state.tracks, ml, mr);
                Track rendered;
                rendered.name = "Mix";
                rendered.sample_rate = sr;
                rendered.channels = {std::move(ml), std::move(mr)};
                state.tracks.clear();
                state.tracks.push_back(std::move(rendered));
                push_undo();
            } else if (cmd.name == "Undo") {
                if (hist_idx > 0) {
                    --hist_idx;
                    state = history[hist_idx];
                }
            } else if (cmd.name == "Redo") {
                if (hist_idx + 1 < history.size()) {
                    ++hist_idx;
                    state = history[hist_idx];
                }
            }
        }

        std::vector<float> ml, mr;
        mix_stereo(state.tracks, ml, mr);
        Json::Array lbl_arr;
        for (const auto& l : state.labels) {
            lbl_arr.emplace_back(Json::Object{
                {"t0", l.t0}, {"t1", l.t1}, {"title", l.title}
            });
        }
        return Json(Json::Object{
            {"ok", true},
            {"result", Json::Object{
                {"track_count", static_cast<int>(state.tracks.size())},
                {"label_count", static_cast<int>(state.labels.size())},
                {"undo_index", static_cast<int>(hist_idx)},
                {"undo_len", static_cast<int>(history.size())},
                {"selection", Json::Array{state.sel_t0, state.sel_t1}},
                {"mixed_left", f32_vec_to_json(ml)},
                {"mixed_right", f32_vec_to_json(mr)},
                {"labels", Json(std::move(lbl_arr))}
            }}
        });
    }

    return Json(Json::Object{{"ok", false}, {"error", "unknown op: " + op}});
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
            Json::Object obj = resp.as_obj();
            if (req.as_obj().count("id")) {
                obj["id"] = req.at("id");
            }
            std::cout << Json(std::move(obj)).dump() << "\n";
        } catch (const std::exception& e) {
            Json err(Json::Object{{"ok", false}, {"error", std::string(e.what())}});
            std::cout << err.dump() << "\n";
        }
    }
    return 0;
}
