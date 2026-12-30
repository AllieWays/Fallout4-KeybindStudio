includes("lib/commonlibf4rd")

set_project("AllieWays_KeybindStudioLive")
set_version("1.1.4")
set_license("MIT")

add_rules("mode.debug", "mode.releasedbg", "mode.release")
add_rules("plugin.vsxmake.autoupdate")

target("AllieWays_KeybindStudioLive")
    add_rules("commonlibf4rd.plugin")
