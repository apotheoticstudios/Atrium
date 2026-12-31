-- Built on GitHub's Windows computers only, see .github/workflows/phase1.yml.
-- SPDX-License-Identifier: GPL-3.0-only
-- The extra permissions in EXCEPTIONS.md count too, see README.md.
set_xmakever("3.0.0")
includes("lib/commonlibsse-ng")

set_project("AtriumSettings")
set_version("1.0.0")
set_license("GPL-3.0")
set_languages("c++23")
set_encodings("utf-8")
set_warnings("allextra")
add_rules("mode.releasedbg")
set_defaultmode("releasedbg")

target("AtriumSettings")
    add_rules("commonlibsse-ng.plugin", { name = "AtriumSettings", author = "Atrium" })
    add_files("src/main.cpp")
    add_cxflags("cl::/Zc:preprocessor", "cl::/wd4201")
    add_defines("NOMINMAX")

target("core")
    set_kind("binary")
    set_default(false)
    set_warnings("allextra", "error")
    add_files("tests/core.cpp")
