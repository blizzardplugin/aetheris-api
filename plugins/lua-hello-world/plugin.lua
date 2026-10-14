-- Callbacks são limitados pelo supervisor; o plugin não recebe memória do engine.
function on_load() aetheris.log("Plugin Lua brasileiro carregado.") end
function on_enable() aetheris.register_command("luabrasil") end
function on_disable() end
function on_unload() end
function on_error() end
function on_tick(tick) end
function on_command(name)
    if name == "luabrasil" then
        aetheris.log("Lua isolado: engenharia brasileira. Desempenho sem fronteiras.")
    end
end
