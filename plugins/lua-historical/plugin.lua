-- Caminho relativo: o host resolve HistoricoBrasil/estado.bin dentro do mundo.
function on_load()
    local existe = pcall(aetheris.legacy_data_size, 'estado.bin')
    if not existe then
        aetheris.legacy_data_write('estado.bin', 'Engenharia brasileira\0')
    end
end
function on_enable()
    aetheris.register_command('historico')
end
function on_command(_)
    local tamanho = aetheris.legacy_data_size('estado.bin')
    aetheris.log('Estado histórico disponível: ' .. tamanho .. ' bytes.')
end
function on_disable() end
function on_unload() end
function on_error() end
