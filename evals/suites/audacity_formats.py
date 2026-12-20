"""
Evaluation Suite for audacity-formats (Audacity 3.7.9 lib-uuid, lib-string-utils, lib-xml).

Covers UUID parsing/formatting, URL encode/decode, URI & query parsing,
FromChars/ToChars numeric parsing/formatting, and UTF-8 XML escaping.
"""

from __future__ import annotations

import random
import string
from typing import Any


def public_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    # 1. UUID
    for i, s in enumerate([
        "550e8400-e29b-41d4-a716-446655440000",
        "{550E8400-E29B-41D4-A716-446655440000}",
        "00000000-0000-0000-0000-000000000000",
        "not-a-uuid",
        "",
    ]):
        cases.append({
            "id": f"pub_uuid_{i}",
            "op": "uuid_parse_format",
            "edge_tag": "standard",
            "tolerance": "exact",
            "args": {"input": s},
        })

    # 2. URL encode / decode
    for i, s in enumerate(["hello world!", "a-b_c.d~e", "100% pure/safe?x=1&y=2", ""]):
        cases.append({
            "id": f"pub_urlencode_{i}",
            "op": "url_encode",
            "edge_tag": "standard",
            "tolerance": "exact",
            "args": {"input": s},
        })
    for i, s in enumerate(["hello%20world%21", "a%2Fb%3Fc%3D1", "plain"]):
        cases.append({
            "id": f"pub_urldecode_{i}",
            "op": "url_decode",
            "edge_tag": "standard",
            "tolerance": "exact",
            "args": {"input": s},
        })

    # 3. URI & Query parsing
    for i, u in enumerate([
        "https://user:pass@example.com:8443/a/b/c?k1=v1&k2=v2#sec",
        "http://localhost/path",
        "audacity://open?file=test.aup3",
    ]):
        cases.append({
            "id": f"pub_uri_{i}",
            "op": "parse_uri",
            "edge_tag": "standard",
            "tolerance": "exact",
            "args": {"uri": u},
        })
    cases.append({
        "id": "pub_query_0",
        "op": "parse_uri_query",
        "edge_tag": "standard",
        "tolerance": "exact",
        "args": {"query": "a=1&b=two&c="},
    })

    # 4. FromChars / ToChars
    for i, s in enumerate(["0", "42", "-1234567890", "9223372036854775807", "-9223372036854775808"]):
        cases.append({
            "id": f"pub_from_i64_{i}",
            "op": "from_chars_i64",
            "edge_tag": "standard",
            "tolerance": "exact",
            "args": {"input": s},
        })
        cases.append({
            "id": f"pub_to_i64_{i}",
            "op": "to_chars_i64",
            "edge_tag": "standard",
            "tolerance": "exact",
            "args": {"value": s},
        })
    for i, s in enumerate(["0", "1", "2", "true", ""]):
        cases.append({
            "id": f"pub_from_bool_{i}",
            "op": "from_chars_bool",
            "edge_tag": "standard",
            "tolerance": "exact",
            "args": {"input": s},
        })
    for i, s in enumerate(["0.0", "3.141592653589793", "-1e-6", "44100"]):
        cases.append({
            "id": f"pub_from_f64_{i}",
            "op": "from_chars_f64",
            "edge_tag": "standard",
            "tolerance": "f64_tight",
            "args": {"input": s},
        })

    # 5. XML escaping
    for i, s in enumerate(["plain text", """<tag attr="v">&'x'</tag>""", "line1\n\tline2\r\n"]):
        cases.append({
            "id": f"pub_xml_esc_{i}",
            "op": "xml_escape",
            "edge_tag": "standard",
            "tolerance": "exact",
            "args": {"input": s},
        })

    return cases


def hidden_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []

    # Edge UUIDs: missing closing brace, wrong length, bad hex, mixed case, hyphens in weird places
    for i, s in enumerate([
        "{550e8400-e29b-41d4-a716-446655440000",
        "550e8400-e29b-41d4-a716-446655440000}",
        "550e8400-e29b-41d4-a716-44665544000g",
        "550e8400-e29b-41d4-a716-44665544000",
        "ffffffff-ffff-ffff-ffff-ffffffffffff",
        "01234567-89ab-cdef-FEDC-BA9876543210",
    ]):
        cases.append({
            "id": f"hid_uuid_{i}",
            "op": "uuid_parse_format",
            "edge_tag": "edge_uuid",
            "tolerance": "exact",
            "args": {"input": s},
        })

    # Edge URL decode: truncated percent escape at end!
    for i, s in enumerate(["abc%", "abc%2", "abc%20def%0A", "100%25%7E", "a+b"]):
        cases.append({
            "id": f"hid_urldecode_{i}",
            "op": "url_decode",
            "edge_tag": "truncated_and_mixed",
            "tolerance": "exact",
            "args": {"input": s},
        })

    # Edge URL encode: UTF-8 multibyte, spaces, punctuation, all unreserved chars
    for i, s in enumerate(["café ♫", "C♯/D♭", "a=1&b=2#frag", "AZaz09-_.~"]):
        cases.append({
            "id": f"hid_urlencode_{i}",
            "op": "url_encode",
            "edge_tag": "utf8_and_reserved",
            "tolerance": "exact",
            "args": {"input": s},
        })

    # Edge URIs: missing scheme, empty path, query without value, fragment before/after query, custom delimiter
    for i, u in enumerate([
        "",
        "example.com",
        "example.com:8080",
        "user@host:90/p/q",
        "https://host/?a=1#f?notquery",
        "file:///tmp/my%20project.aup3",
    ]):
        cases.append({
            "id": f"hid_uri_{i}",
            "op": "parse_uri",
            "edge_tag": "edge_uri",
            "tolerance": "exact",
            "args": {"uri": u},
        })
    for i, (q, d) in enumerate([("", "&"), ("flag&k=v=extra&empty=", "&"), ("a=1;b=2", ";")]):
        cases.append({
            "id": f"hid_query_{i}",
            "op": "parse_uri_query",
            "edge_tag": "edge_query",
            "tolerance": "exact",
            "args": {"query": q, "delimiter": d},
        })

    # Edge FromChars i64 / u64: overflow, trailing chars, leading plus, minus only, empty, huge
    for i, s in enumerate([
        "",
        "-",
        "+5",
        "123abc",
        "-0",
        "000000000000000000000042",
        "9223372036854775808",
        "-9223372036854775809",
        "99999999999999999999999",
    ]):
        cases.append({
            "id": f"hid_from_i64_{i}",
            "op": "from_chars_i64",
            "edge_tag": "overflow_and_syntax",
            "tolerance": "exact",
            "args": {"input": s},
        })
    for i, s in enumerate([
        "",
        "-1",
        "0",
        "18446744073709551615",
        "18446744073709551616",
        "42xyz",
    ]):
        cases.append({
            "id": f"hid_from_u64_{i}",
            "op": "from_chars_u64",
            "edge_tag": "unsigned_bounds",
            "tolerance": "exact",
            "args": {"input": s},
        })

    # Edge FromChars f64: invalid strings, trailing garbage, scientific notation
    for i, s in enumerate(["1.5e10", "-0.000125", "12.34abc", "", "notanumber"]):
        cases.append({
            "id": f"hid_from_f64_{i}",
            "op": "from_chars_f64",
            "edge_tag": "edge_float",
            "tolerance": "f64_tight",
            "args": {"input": s},
        })

    # Edge XML escaping: control characters 0x01..0x1F (expat compatibility table!)
    ctrl_str = "".join(chr(c) for c in range(1, 32)) + "ok<>&\"'"
    cases.append({
        "id": "hid_xml_ctrl_chars",
        "op": "xml_escape",
        "edge_tag": "control_char_filter",
        "tolerance": "exact",
        "args": {"input": ctrl_str},
    })
    cases.append({
        "id": "hid_xml_utf8",
        "op": "xml_escape",
        "edge_tag": "utf8_passthrough",
        "tolerance": "exact",
        "args": {"input": "Audio Track — C♯4 & D♭5 \"Master\""},
    })

    return cases


def fuzz_cases(seed: int) -> list[dict[str, Any]]:
    rng = random.Random(seed)
    cases: list[dict[str, Any]] = []
    hex_chars = "0123456789abcdefABCDEF"

    # 25 random valid & braced UUIDs
    for i in range(25):
        raw = "".join(rng.choice(hex_chars) for _ in range(32))
        formatted = f"{raw[0:8]}-{raw[8:12]}-{raw[12:16]}-{raw[16:20]}-{raw[20:32]}"
        if rng.random() < 0.4:
            formatted = "{" + formatted + "}"
        cases.append({
            "id": f"fuzz_{seed}_uuid_{i}",
            "op": "uuid_parse_format",
            "edge_tag": "fuzz_uuid",
            "tolerance": "exact",
            "args": {"input": formatted},
        })

    # 30 random URL encode + roundtrip decode
    alphabet = string.ascii_letters + string.digits + " -_.~!@#$%^&*()+=[]{};:',<>/?\\|"
    for i in range(30):
        s = "".join(rng.choice(alphabet) for _ in range(rng.randint(0, 48)))
        cases.append({
            "id": f"fuzz_{seed}_urlenc_{i}",
            "op": "url_encode",
            "edge_tag": "fuzz_url",
            "tolerance": "exact",
            "args": {"input": s},
        })

    # 25 random i64 parse + format
    for i in range(25):
        val = rng.randint(-(1 << 63), (1 << 63) - 1)
        s = str(val)
        cases.append({
            "id": f"fuzz_{seed}_i64_from_{i}",
            "op": "from_chars_i64",
            "edge_tag": "fuzz_i64",
            "tolerance": "exact",
            "args": {"input": s},
        })
        cases.append({
            "id": f"fuzz_{seed}_i64_to_{i}",
            "op": "to_chars_i64",
            "edge_tag": "fuzz_i64",
            "tolerance": "exact",
            "args": {"value": s},
        })

    # 30 random XML strings including control chars
    xml_chars = [chr(c) for c in range(1, 127)]
    for i in range(30):
        s = "".join(rng.choice(xml_chars) for _ in range(rng.randint(0, 64)))
        cases.append({
            "id": f"fuzz_{seed}_xml_{i}",
            "op": "xml_escape",
            "edge_tag": "fuzz_xml",
            "tolerance": "exact",
            "args": {"input": s},
        })

    return cases


def benchmark_cases() -> list[tuple[str, list[dict[str, Any]]]]:
    rng = random.Random(777)
    hex_chars = "0123456789abcdef"
    uuids = []
    for i in range(500):
        raw = "".join(rng.choice(hex_chars) for _ in range(32))
        s = f"{raw[0:8]}-{raw[8:12]}-{raw[12:16]}-{raw[16:20]}-{raw[20:32]}"
        uuids.append({"id": f"b_u_{i}", "op": "uuid_parse_format", "args": {"input": s}})

    big_xml = ("<waveclip name=\"Track &amp; 'Lead'\" offset=\"12.345\">\n\t" * 200)
    xml_cases = [{"id": f"b_x_{i}", "op": "xml_escape", "args": {"input": big_xml}} for i in range(20)]

    url_big = "https://example.com/audio track/mix #1?rate=48000&gain=+3.5dB " * 100
    url_cases = [{"id": f"b_url_{i}", "op": "url_encode", "args": {"input": url_big}} for i in range(25)]

    return [
        ("uuid_parse_format_x500", uuids),
        ("xml_escape_10k_x20", xml_cases),
        ("url_encode_6k_x25", url_cases),
    ]
