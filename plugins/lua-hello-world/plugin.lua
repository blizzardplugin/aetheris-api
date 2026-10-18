-- O processo recebe cópias limitadas; handles são strings decimais de 64 bits.
function on_load() aetheris.log("Plugin Lua brasileiro carregado.") end
function on_enable()
    aetheris.register_command("luabrasil")
    aetheris.subscribe_event(1, 0) -- Chat, antes do broadcast.
    aetheris.task_schedule(20, 0) -- Execução única após 20 ticks.
end
function on_disable() end
function on_unload() end
function on_error() end
function on_tick(tick) end
function on_task(id) aetheris.log("Tarefa Lua executada dentro das cotas.") end
function on_event(kind, player, cancelled)
    if kind == 1 then
        local world = aetheris.player_world(player)
        local feet = aetheris.player_position(player)
        local block = aetheris.world_block(world, math.floor(feet[1]), math.floor(feet[2])-1, math.floor(feet[3]))
        assert(block >= 0)
        -- Política de exemplo: o veto anterior nunca é desfeito.
        return cancelled or aetheris.event_read() == "bloqueado_pelo_lua"
    end
    return cancelled
end
function on_command(name)
    if name == "luabrasil" then
        local player = aetheris.sender_id()
        if player ~= "0" then
            local slot = aetheris.inventory_read(player, 0, 0)
            assert(slot.count >= 0)
            local entity = aetheris.entity_at(0)
            if entity then aetheris.entity_read(aetheris.player_world(player), entity) end
        end
        aetheris.log("Lua isolado: engenharia brasileira. Desempenho sem fronteiras.")
    end
end
