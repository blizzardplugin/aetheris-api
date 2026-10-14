# API Lua isolada

O exemplo completo está em [plugin.lua](../../plugins/lua-hello-world/plugin.lua), com manifesto ao lado. `aetheris.log` e `aetheris.register_command` são as duas funções host implementadas; lifecycle, tick e command são callbacks reais. [Limites e isolamento](../../docs/plugin-api/LUA.md). Não há equivalência com a API PHP nem World/Player Lua nesta versão.
