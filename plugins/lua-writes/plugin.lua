function on_load() end
function on_enable() aetheris.register_command('luaescrever') end
function on_disable() end
function on_unload() end
function on_error() end
function on_command(name)
  local world, player = aetheris.world_id(), aetheris.sender_id()
  local before = aetheris.inventory_read(player, 0, 1).bytes
  local after = string.char(10,1,4,0,0) .. string.rep('\0', #before-5) -- quatro lingotes de ouro (266)
  aetheris.inventory_set_slots(world, player, {{area=0,slot=1,before=before,after=after}})
  aetheris.player_set_health(world, player, 18.6875)
  aetheris.player_set_food(world, player, 9)
  aetheris.player_add_effect(world, player, 1, 200, 0)
  aetheris.world_set_time(world, 12000)
  aetheris.player_send_message(world, player, 'Escritas Lua admitidas')
end
