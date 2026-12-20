// Standalone C++ Reference Oracle for Audacity 3.7.9 string/format/UUID/XML utilities.
// Compiled directly against unmodified upstream Audacity 3.7.9 C++ sources:
//   lib-uuid/Uuid.cpp, lib-string-utils/{FromChars,ToChars,UrlEncode,UrlDecode,UriParser}.cpp

#include "mini_json.hpp"

#include "FromChars.h"
#include "ToChars.h"
#include "UriParser.h"
#include "UrlDecode.h"
#include "UrlEncode.h"
#include "Uuid.h"

#include <cstdint>
#include <iostream>
#include <string>
#include <string_view>
#include <vector>

// Exact charXMLCompatiblity table from libraries/lib-xml/XMLWriter.cpp
static const int charXMLCompatiblity[32] = {
    0, 0, 0, 0, 0, 0, 0, 0,
    0, 1, 1, 0, 0, 1, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0,
};

static std::string xml_escape_utf8(std::string_view value) {
    std::string out;
    out.reserve(value.size());
    for (char c : value) {
        switch (c) {
            case '\'': out += "&apos;"; break;
            case '"':  out += "&quot;"; break;
            case '&':  out += "&amp;"; break;
            case '<':  out += "&lt;"; break;
            case '>':  out += "&gt;"; break;
            default:
                if (static_cast<uint8_t>(c) > 0x1F || charXMLCompatiblity[static_cast<uint8_t>(c)] != 0) {
                    out.push_back(c);
                }
                break;
        }
    }
    return out;
}

static Json handle_case(const Json& req) {
    const std::string op = req.at("op").as_str();
    const Json& args = req.at("args");

    if (op == "uuid_parse_format") {
        const std::string s = args.at("input").as_str();
        auto u = audacity::Uuid::FromString(s);
        return Json(Json::Object{
            {"ok", true},
            {"result", Json::Object{
                {"is_nil", u.IsNil()},
                {"canonical", u.ToString()},
                {"hex", u.ToHexString()},
            }}
        });
    }

    if (op == "url_encode") {
        return Json(Json::Object{
            {"ok", true},
            {"result", audacity::UrlEncode(args.at("input").as_str())}
        });
    }

    if (op == "url_decode") {
        return Json(Json::Object{
            {"ok", true},
            {"result", audacity::UrlDecode(args.at("input").as_str())}
        });
    }

    if (op == "parse_uri") {
        const std::string s = args.at("uri").as_str();
        UriFields f = ParseUri(s);
        return Json(Json::Object{
            {"ok", true},
            {"result", Json::Object{
                {"scheme", std::string(f.Scheme)},
                {"user_info", std::string(f.UserInfo)},
                {"host", std::string(f.Host)},
                {"port", std::string(f.Port)},
                {"path", std::string(f.Path)},
                {"query", std::string(f.Query)},
                {"fragment", std::string(f.Fragment)},
            }}
        });
    }

    if (op == "parse_uri_query") {
        const std::string q = args.at("query").as_str();
        const std::string delim = args.has("delimiter") ? args.at("delimiter").as_str() : "&";
        auto fields = ParseUriQuery(q, delim);
        Json::Object obj;
        for (const auto& kv : fields) {
            obj.emplace(std::string(kv.first), std::string(kv.second));
        }
        return Json(Json::Object{{"ok", true}, {"result", Json(std::move(obj))}});
    }

    if (op == "from_chars_i64") {
        const std::string s = args.at("input").as_str();
        long long val = 0;
        auto res = FromChars(s.data(), s.data() + s.size(), val);
        std::string ec = "ok";
        if (res.ec == std::errc::invalid_argument) ec = "invalid_argument";
        else if (res.ec == std::errc::result_out_of_range) ec = "out_of_range";
        return Json(Json::Object{
            {"ok", true},
            {"result", Json::Object{
                {"ec", ec},
                {"consumed", static_cast<int>(res.ptr - s.data())},
                {"value", std::to_string(val)},
            }}
        });
    }

    if (op == "from_chars_u64") {
        const std::string s = args.at("input").as_str();
        unsigned long long val = 0;
        auto res = FromChars(s.data(), s.data() + s.size(), val);
        std::string ec = "ok";
        if (res.ec == std::errc::invalid_argument) ec = "invalid_argument";
        else if (res.ec == std::errc::result_out_of_range) ec = "out_of_range";
        return Json(Json::Object{
            {"ok", true},
            {"result", Json::Object{
                {"ec", ec},
                {"consumed", static_cast<int>(res.ptr - s.data())},
                {"value", std::to_string(val)},
            }}
        });
    }

    if (op == "from_chars_bool") {
        const std::string s = args.at("input").as_str();
        bool val = false;
        auto res = FromChars(s.data(), s.data() + s.size(), val);
        std::string ec = (res.ec == std::errc()) ? "ok" : "invalid_argument";
        return Json(Json::Object{
            {"ok", true},
            {"result", Json::Object{
                {"ec", ec},
                {"consumed", static_cast<int>(res.ptr - s.data())},
                {"value", val},
            }}
        });
    }

    if (op == "from_chars_f64") {
        const std::string s = args.at("input").as_str();
        double val = 0.0;
        auto res = FromChars(s.data(), s.data() + s.size(), val);
        if (res.ec != std::errc() || res.ptr != s.data() + s.size()) {
            return Json(Json::Object{{"ok", false}, {"error", "parse_failed"}});
        }
        return Json(Json::Object{{"ok", true}, {"result", val}});
    }

    if (op == "to_chars_i64") {
        long long val = std::stoll(args.at("value").as_str());
        char buf[64];
        auto res = ToChars(buf, buf + sizeof(buf), val);
        if (res.ec != std::errc()) {
            return Json(Json::Object{{"ok", false}, {"error", "overflow"}});
        }
        return Json(Json::Object{{"ok", true}, {"result", std::string(buf, res.ptr)}});
    }

    if (op == "to_chars_f64") {
        double val = args.at("value").as_num();
        int digits = args.at("digits").as_int();
        char buf[128];
        auto res = ToChars(buf, buf + sizeof(buf), val, digits);
        if (res.ec != std::errc()) {
            return Json(Json::Object{{"ok", false}, {"error", "overflow"}});
        }
        return Json(Json::Object{{"ok", true}, {"result", std::string(buf, res.ptr)}});
    }

    if (op == "xml_escape") {
        return Json(Json::Object{
            {"ok", true},
            {"result", xml_escape_utf8(args.at("input").as_str())}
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
