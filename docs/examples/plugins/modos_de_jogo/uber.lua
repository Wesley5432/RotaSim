-- plugins/modos_de_jogo/uber.lua: o modo Motorista de App.
--
-- Fique online e chegam pedidos de corrida: um passageiro num ponto do mapa quer ir a outro.
-- Aceite, vá até a coluna verde, pare e abra a porta; leve-o até a coluna azul com cuidado.
-- Freadas, curvas fortes, excesso de velocidade e batidas tiram conforto, e o conforto vira
-- a nota da corrida. Cinco estrelas às vezes rendem gorjeta. Horário de pico e chuva deixam
-- o preço dinâmico mais alto.

local C = require("comum")
local ui = omsi.ui

local M = { id = "uber", nome = "Motorista de App", icone = "directions_car", cor = "#1DB954" }

local PAINEL = "uber"
local VERDE, AZUL = { 0.1, 0.85, 0.35 }, { 0.2, 0.5, 1.0 }
local RAIO = 22

local NOMES = {
  "Ana", "Bruno", "Camila", "Diego", "Eduarda", "Felipe", "Gabriela", "Henrique", "Isabela",
  "João", "Larissa", "Marcos", "Natália", "Otávio", "Paula", "Rafael", "Sabrina", "Thiago",
  "Vanessa", "Wellington", "Dona Cida", "Seu Jorge", "Tia Rose", "Pastor Valdir",
}

-- Como cada tipo de passageiro joga
local PERFIS = {
  { nome = "Comum", peso = 5, embarque = 4, conforto = 1.0 },
  { nome = "Com pressa", peso = 2, embarque = 3, conforto = 0.8, pressa = true },
  { nome = "Com bagagem", peso = 2, embarque = 10, conforto = 1.0, extra = 4 },
  { nome = "Exigente", peso = 1, embarque = 5, conforto = 1.6, gorjeta = 0.6 },
  { nome = "Idoso(a)", peso = 1, embarque = 8, conforto = 1.4 },
}

local cfg = {}
local carreira = omsi.storage.get("uber") or { corridas = 0, ganhos = 0, estrelas = 0, km = 0, canceladas = 0 }
local hoje = { corridas = 0, ganhos = 0 }

local estado = "offline" -- offline, esperando, oferta, buscando, embarque, viagem, desembarque
local proxima_oferta = 0
local corrida = nil
local relogio = 0 -- contador do estado atual, segundos de jogo

local function salvar()
  omsi.storage.set("uber", carreira)
end

local function nota_media()
  if carreira.corridas == 0 then return 5 end
  return carreira.estrelas / carreira.corridas
end

local function sortear_perfil()
  local total = 0
  for _, p in ipairs(PERFIS) do total = total + p.peso end
  local r = omsi.util.random() * total
  for _, p in ipairs(PERFIS) do
    r = r - p.peso
    if r <= 0 then return p end
  end
  return PERFIS[1]
end

--- O multiplicador do preço dinâmico: pico, madrugada e chuva.
local function dinamica()
  local h = C.hora()
  local m = 1.0
  if (h >= 6.5 and h < 9) or (h >= 17 and h < 19.5) then m = m + 0.5 end
  if h >= 23 or h < 5 then m = m + 0.2 end
  local ok, tipo, forca = pcall(omsi.weather.precipitation)
  if ok and tipo and tipo ~= "none" then m = m + 0.3 * (forca or 0.5) + 0.1 end
  return math.floor(m * 10 + 0.5) / 10
end

local function preco(km, minutos, din, perfil)
  return (cfg.uber_bandeirada + km * cfg.uber_por_km + minutos * cfg.uber_por_min + (perfil.extra or 0)) * din
end

local function proximo_intervalo()
  local base = cfg.uber_intervalo
  return base * (0.5 + omsi.util.random())
end

local function mudar(novo)
  estado, relogio = novo, 0
end

local function limpar_marcadores()
  C.desmarcar("uber_embarque")
  C.desmarcar("uber_destino")
end

local function criar_oferta()
  C.coletar_lugares()
  local x, y = omsi.position()
  if not x then return nil end
  local origem = C.escolher_lugar(x, y, 120, 1500, nil, 30)
  if not origem then return nil end
  local destino = C.escolher_lugar(origem.x, origem.y, 600, 4500, origem, 150)
  if not destino then return nil end
  local reta = C.dist(destino, origem.x, origem.y)
  local km = reta * 1.35 / 1000 -- as ruas não são retas
  local minutos = km / 25 * 60
  local perfil = sortear_perfil()
  local din = dinamica()
  return {
    nome = NOMES[omsi.util.random(1, #NOMES)],
    nota = 4 + omsi.util.random(0, 10) / 10,
    perfil = perfil,
    origem = origem,
    destino = destino,
    km = km,
    minutos = minutos,
    dinamica = din,
    estimativa = preco(km, minutos, din, perfil),
    ate_embarque = C.dist(origem, x, y),
    conforto = 100,
    km_rodado = 0,
    tempo = 0,
  }
end

local function avisar(texto, icone, cor, segundos)
  ui.toast(texto, { title = M.nome, icon = icone or M.icone, color = cor or M.cor, seconds = segundos or 5 })
end

local function cancelar(motivo, culpa_do_motorista)
  if corrida and culpa_do_motorista then
    carreira.canceladas = carreira.canceladas + 1
    salvar()
  end
  limpar_marcadores()
  corrida = nil
  mudar("esperando")
  proxima_oferta = proximo_intervalo()
  if motivo then avisar(motivo, "close", "#C62828") end
end

local function aceitar()
  if estado ~= "oferta" or not corrida then return end
  mudar("buscando")
  corrida.prazo_busca = (corrida.ate_embarque * 1.4 / 1000) / 20 * 3600 + 240
  C.marcar("uber_embarque", corrida.origem, VERDE)
  avisar(string.format("Busque %s em %s", corrida.nome, corrida.origem.nome), "person")
end

local function recusar()
  if estado ~= "oferta" then return end
  corrida = nil
  mudar("esperando")
  proxima_oferta = proximo_intervalo()
end

local function terminar()
  local c = corrida
  local km = math.max(c.km_rodado / 1000, c.km * 0.6)
  km = math.min(km, c.km * 1.6) -- desvio grande não vira dinheiro
  local minutos = math.min(c.tempo / 60, c.minutos * 2)
  local valor = preco(km, minutos, c.dinamica, c.perfil)
  local estrelas = 1
  if c.conforto >= 90 then estrelas = 5
  elseif c.conforto >= 75 then estrelas = 4
  elseif c.conforto >= 55 then estrelas = 3
  elseif c.conforto >= 35 then estrelas = 2 end
  local extras = {}
  if c.perfil.pressa then
    if c.tempo < c.minutos * 60 then
      valor = valor * 1.2
      extras[#extras + 1] = "chegou rápido (+20%)"
    else
      estrelas = math.max(1, estrelas - 1)
      extras[#extras + 1] = "demorou (-1 estrela)"
    end
  end
  local gorjeta = 0
  if estrelas == 5 and omsi.util.random() < (c.perfil.gorjeta or 0.35) then
    gorjeta = omsi.util.random(2, 12)
    extras[#extras + 1] = "gorjeta " .. C.reais(gorjeta)
  end
  local ganho = valor * (1 - cfg.uber_taxa / 100) + gorjeta
  C.pagar(ganho)
  carreira.corridas = carreira.corridas + 1
  carreira.ganhos = carreira.ganhos + ganho
  carreira.estrelas = carreira.estrelas + estrelas
  carreira.km = carreira.km + c.km_rodado / 1000
  hoje.corridas, hoje.ganhos = hoje.corridas + 1, hoje.ganhos + ganho
  salvar()
  local texto = string.format("%s avaliou %s  ·  +%s", c.nome, C.estrelas(estrelas), C.reais(ganho))
  if #extras > 0 then texto = texto .. "\n" .. table.concat(extras, ", ") end
  avisar(texto, "star", "#F9A825", 8)
  omsi.log(string.format("corrida %s: %.2f km, conforto %.0f, %d estrelas, %.2f", c.nome, c.km_rodado / 1000, c.conforto, estrelas, ganho))
  limpar_marcadores()
  corrida = nil
  mudar("esperando")
  proxima_oferta = proximo_intervalo()
end

-- ---------------------------------------------------------------------------------------
-- O painel

local function linha(a, b, cor)
  return { type = "row", align = "between", children = {
    { type = "text", text = a, color = "#C8C8C8" },
    { type = "text", text = b, weight = "bold", color = cor },
  } }
end

local function bloco_rumo(lugar, titulo)
  local d, icone, texto = C.rumo(lugar)
  if not d then return { type = "text", text = "Entre num veículo.", color = "#C8C8C8" } end
  return { type = "row", children = {
    { type = "icon", id = "seta", name = icone, size = 32, color = M.cor },
    { type = "text", text = titulo .. "\n" .. lugar.nome, grow = true },
    { type = "text", id = "dist", text = omsi.fmt.distance(d) .. "\n" .. texto, align = "right", weight = "bold" },
  } }
end

local function painel()
  local filhos = {
    { type = "row", children = {
      { type = "icon", name = M.icone, color = M.cor },
      { type = "text", text = "RotaSim Motorista", size = 16, weight = "bold", grow = true },
      { type = "badge", text = C.reais(hoje.ganhos), color = "#2E7D32" },
    } },
  }
  local function add(e) filhos[#filhos + 1] = e end
  local c = corrida
  if estado == "offline" then
    add({ type = "text", text = "Você está offline. Fique online para receber corridas.", color = "#C8C8C8" })
    add({ type = "button", id = "online", text = "Ficar online", icon = "power_settings_new" })
  elseif estado == "esperando" then
    add({ type = "text", text = "Procurando passageiros…", weight = "medium" })
    add({ type = "bar", id = "procura", value = 1 - math.max(0, proxima_oferta) / math.max(1, cfg.uber_intervalo * 1.5) })
    add(linha("Preço dinâmico agora", string.format("%.1fx", dinamica()), dinamica() > 1 and "#FFB74D" or nil))
    add({ type = "button", id = "offline", text = "Ficar offline", icon = "power_settings_new" })
  elseif estado == "oferta" and c then
    add({ type = "box", color = M.cor, children = {
      { type = "text", text = string.format("%s  ·  %s %.1f", c.nome, "★", c.nota), weight = "bold", size = 15 },
      { type = "text", text = c.perfil.nome, color = "#C8C8C8" },
    } })
    add(linha("Embarque", string.format("%s (%s)", c.origem.nome, omsi.fmt.distance(c.ate_embarque))))
    add(linha("Destino", c.destino.nome))
    add(linha("Viagem", string.format("%.1f km  ·  ~%d min", c.km, math.ceil(c.minutos))))
    add(linha("Você recebe", C.reais(c.estimativa * (1 - cfg.uber_taxa / 100)), "#81C784"))
    if c.dinamica > 1 then add(linha("Dinâmico", string.format("%.1fx", c.dinamica), "#FFB74D")) end
    add({ type = "bar", id = "prazo", value = 1 - relogio / cfg.uber_tempo_aceite, color = M.cor })
    add({ type = "row", children = {
      { type = "button", id = "aceitar", text = "Aceitar", icon = "check", grow = true },
      { type = "button", id = "recusar", text = "Recusar", icon = "close", grow = true },
    } })
  elseif (estado == "buscando" or estado == "embarque") and c then
    add(bloco_rumo(c.origem, "Buscar " .. c.nome))
    if estado == "embarque" then
      add({ type = "text", text = "Embarcando…", weight = "medium" })
      add({ type = "bar", id = "embarque", value = relogio / c.perfil.embarque, color = M.cor })
    else
      add({ type = "text", text = "Pare perto da coluna verde e abra a porta.", color = "#C8C8C8", size = 12 })
    end
    add({ type = "button", id = "cancelar", text = "Cancelar corrida", icon = "close" })
  elseif (estado == "viagem" or estado == "desembarque") and c then
    add(bloco_rumo(c.destino, "Levar " .. c.nome .. " até"))
    add(linha("Conforto", string.format("%.0f%%  %s", c.conforto, C.estrelas(c.conforto / 20))))
    add({ type = "bar", id = "conforto", value = c.conforto / 100, color = c.conforto > 75 and "#43A047" or (c.conforto > 45 and "#FDD835" or "#E53935") })
    add(linha("Rodado", string.format("%.1f km  ·  %s", c.km_rodado / 1000, omsi.fmt.duration(c.tempo))))
    if estado == "desembarque" then
      add({ type = "bar", id = "desembarque", value = relogio / 3, color = M.cor })
    else
      add({ type = "text", text = "No destino, pare perto da coluna azul e abra a porta.", color = "#C8C8C8", size = 12 })
    end
  end
  add({ type = "divider" })
  add(linha("Nota", string.format("%.2f  ·  %d corridas", nota_media(), carreira.corridas)))
  add(linha("Carteira", C.reais(C.saldo()), "#81C784"))
  return { anchor = "right", x = 16, y = 0, width = 330, accent = M.cor, draggable = true, grab = true, children = filhos }
end

function M.mostrar()
  ui.set(PAINEL, painel())
end

-- ---------------------------------------------------------------------------------------
-- O modo

function M.configurar(c)
  cfg = c
end

function M.ativar()
  hoje = { corridas = 0, ganhos = 0 }
  C.coletar_lugares()
  mudar("offline")
  M.mostrar()
end

function M.desativar()
  if corrida and estado ~= "oferta" then
    carreira.canceladas = carreira.canceladas + 1
    salvar()
  end
  limpar_marcadores()
  corrida = nil
  mudar("offline")
  ui.remove(PAINEL)
end

function M.ficar_online()
  if estado == "offline" then
    mudar("esperando")
    proxima_oferta = math.min(10, proximo_intervalo())
    local n = C.coletar_lugares()
    if n < 2 then
      avisar("Ainda não conheço pontos neste mapa. Dirija um pouco: as paradas por onde você passa viram pontos de corrida.", "info")
    end
  end
end

function M.clique(elemento)
  if elemento == "online" then M.ficar_online()
  elseif elemento == "offline" then
    if corrida then cancelar(nil, true) end
    mudar("offline")
  elseif elemento == "aceitar" then aceitar()
  elseif elemento == "recusar" then recusar()
  elseif elemento == "cancelar" then cancelar("Corrida cancelada por você.", true)
  end
  M.mostrar()
end

--- Atalhos: aceitar e recusar/cancelar sem tirar a mão do volante.
function M.atalho(qual)
  if qual == "sim" then
    if estado == "offline" then M.ficar_online() else aceitar() end
  elseif qual == "nao" then
    if estado == "oferta" then recusar()
    elseif corrida then cancelar("Corrida cancelada por você.", true) end
  end
  M.mostrar()
end

function M.batida(kj)
  if corrida and (estado == "viagem" or estado == "desembarque") then
    local perda = math.min(60, 10 + kj / 4)
    corrida.conforto = math.max(0, corrida.conforto - perda)
    avisar(string.format("%s levou um susto! Conforto -%.0f", corrida.nome, perda), "warning", "#C62828")
  end
end

local acumulado = 0
--- Cada quadro: `dt` segundos de jogo.
function M.quadro(dt)
  relogio = relogio + dt
  local c = corrida
  if estado == "esperando" then
    proxima_oferta = proxima_oferta - dt
    if proxima_oferta <= 0 then
      corrida = criar_oferta()
      if corrida then
        mudar("oferta")
        avisar(string.format("Nova corrida: %s, %.1f km, você recebe ~%s", corrida.nome, corrida.km, C.reais(corrida.estimativa * (1 - cfg.uber_taxa / 100))), "campaign")
      else
        proxima_oferta = proximo_intervalo()
      end
    end
  elseif estado == "oferta" then
    if relogio >= cfg.uber_tempo_aceite then
      recusar()
      avisar("A corrida foi para outro motorista.", "schedule", "#757575")
    end
  elseif estado == "buscando" then
    if C.parado_em(c.origem, RAIO, true) then
      mudar("embarque")
    elseif relogio > c.prazo_busca then
      cancelar(c.nome .. " cansou de esperar e cancelou.", true)
    end
  elseif estado == "embarque" then
    if not C.parado_em(c.origem, RAIO, false) then
      mudar("buscando")
    elseif relogio >= c.perfil.embarque then
      C.desmarcar("uber_embarque")
      C.marcar("uber_destino", c.destino, AZUL)
      mudar("viagem")
      avisar(string.format("%s embarcou. Destino: %s", c.nome, c.destino.nome), "person")
    end
  elseif estado == "viagem" or estado == "desembarque" then
    c.tempo = c.tempo + dt
    local kmh = omsi.speed()
    c.km_rodado = c.km_rodado + kmh / 3.6 * dt
    -- conforto: arrancadas, freadas, curvas, velocidade, porta aberta andando
    local lado, frente = omsi.bus.acceleration()
    local perda = 0
    if lado and math.abs(lado) > 2.2 then perda = perda + (math.abs(lado) - 2.2) * 3 end
    if frente and math.abs(frente) > 2.5 then perda = perda + (math.abs(frente) - 2.5) * 3 end
    local limite = omsi.map.speed_limit()
    if limite and kmh > limite + 8 then perda = perda + (kmh - limite - 8) * 0.08 end
    if kmh > 5 and omsi.bus.doors_open() then perda = perda + 4 end
    c.conforto = math.max(0, c.conforto - perda * c.perfil.conforto * dt)
    if estado == "viagem" and C.parado_em(c.destino, RAIO, true) then
      mudar("desembarque")
    elseif estado == "desembarque" then
      if not C.parado_em(c.destino, RAIO, false) then
        mudar("viagem")
      elseif relogio >= 3 then
        terminar()
      end
    end
  end
  -- o painel: de vez em quando inteiro (a seta e a distância mudam devagar)
  acumulado = acumulado + dt
  if acumulado >= 0.4 then
    acumulado = 0
    M.mostrar()
  end
end

function M.resumo()
  return string.format("%d corridas · nota %.2f · %s", carreira.corridas, nota_media(), C.reais(carreira.ganhos))
end

function M.estado()
  return estado
end

return M
