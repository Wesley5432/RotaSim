-- plugins/modos_de_jogo/onibus.lua: o modo Ônibus, com a economia de quem roda uma linha.
--
-- As linhas e os horários são os do jogo (pegue uma linha e uma tabela no menu do jogo). Com
-- uma linha, você ganha por km rodado em serviço (como a remuneração por quilômetro das
-- concessões de ônibus), fica com a sua parte das passagens vendidas e ganha um bônus por
-- parada feita no horário e por viagem concluída, maior com boa direção e conforto. Pular
-- paradas e atropelar custa caro. O combustível, o desgaste e a oficina saem da carteira como
-- nos outros modos (economia.lua).

local C = require("comum")
local E = require("economia")
local ui = omsi.ui

local M = { id = "onibus", nome = "Ônibus", icone = "directions_bus", cor = "#F47F30" }

local PAINEL = "onibus"
local cfg = {}
local carreira = omsi.storage.get("onibus") or {}
carreira.viagens = carreira.viagens or 0
carreira.paradas = carreira.paradas or 0
carreira.km = carreira.km or 0
carreira.ganhos = carreira.ganhos or 0
local hoje = { viagens = 0, paradas = 0, km = 0, ganhos = 0 }

local ligado = false
local compacto = false
local servico = nil       -- a linha e a tabela de agora ({ line, tour }) ou nil
local km_pendente = 0
local vendas = nil        -- o dinheiro das passagens no último quadro (omsi.bus.sales)
local acumulado, conferir = 0, 0

local function salvar()
  omsi.storage.set("onibus", carreira)
end

local function avisar(texto, icone, cor, segundos)
  ui.toast(texto, { title = M.nome, icon = icone or M.icone, color = cor or M.cor, seconds = segundos or 5 })
end

--- Uma entrada deste modo: na carteira, no extrato e nos ganhos.
local function ganhar(cat, valor, texto)
  if valor <= 0 then return end
  E.lancar(cat, valor, texto)
  hoje.ganhos = hoje.ganhos + valor
  carreira.ganhos = carreira.ganhos + valor
end

local function ler_servico()
  local ok, d = pcall(omsi.duty.get)
  if ok and d and d.line then
    return d
  end
  return nil
end

local function ler_vendas()
  local ok, _, dinheiro = pcall(omsi.bus.sales)
  if ok then return tonumber(dinheiro) end
  return nil
end

-- ---------------------------------------------------------------------------------------
-- O painel

local function linha(a, b, cor)
  return { type = "row", align = "between", children = {
    { type = "text", text = a, color = "#C8C8C8" },
    { type = "text", text = b, weight = "bold", color = cor },
  } }
end

local function painel()
  local l = E.liquido()
  local filhos = {
    { type = "row", children = {
      { type = "icon", name = M.icone, color = M.cor },
      { type = "text", text = "RotaSim Linhas", size = 16, weight = "bold", grow = true },
      { type = "badge", text = C.reais(l), color = l >= 0 and "#2E7D32" or "#C62828" },
      { type = "button", id = "recolher", icon = compacto and "expand_more" or "expand_less" },
    } },
  }
  local function add(e) filhos[#filhos + 1] = e end
  if compacto then
    return { anchor = "right", x = 16, y = 0, width = 300, accent = M.cor, draggable = true, grab = true, children = filhos }
  end
  local d = servico
  if d then
    add(linha("Linha", string.format("%s  ·  tabela %s", tostring(d.line), tostring(d.tour or "-"))))
    if d.next_stop and d.next_stop.name then
      add(linha("Próxima parada", d.next_stop.name))
    end
    if d.delay then
      local atraso = d.delay
      add(linha("Horário", omsi.fmt.delay and omsi.fmt.delay(atraso) or string.format("%+.0f s", atraso),
        math.abs(atraso) <= 60 and "#81C784" or (atraso > 180 and "#E57373" or "#FFB74D")))
    end
    add(linha("Por km em serviço", C.reais(cfg.onibus_por_km or 3.5)))
  else
    add({ type = "text", text = "Fora de serviço. Escolha uma linha e uma tabela no menu do jogo para ganhar por km rodado.", color = "#C8C8C8", size = 12 })
  end
  add({ type = "divider" })
  add({ type = "text", text = "Extrato de hoje", weight = "bold" })
  for _, e in ipairs(E.extrato(12)) do add(e) end
  add(linha("Hoje", string.format("%d viagens  ·  %d paradas no horário  ·  %.1f km", hoje.viagens, hoje.paradas, hoje.km)))
  add(linha("Carteira", C.reais(C.saldo()), C.saldo() >= 0 and "#81C784" or "#E57373"))
  return { anchor = "right", x = 16, y = 0, width = 330, accent = M.cor, draggable = true, grab = true, children = filhos }
end

function M.mostrar()
  if ligado then ui.set(PAINEL, painel()) end
end

-- ---------------------------------------------------------------------------------------
-- O modo

function M.configurar(c)
  cfg = c
end

function M.ativar()
  ligado = true
  hoje = { viagens = 0, paradas = 0, km = 0, ganhos = 0 }
  servico = ler_servico()
  vendas = ler_vendas()
  km_pendente = 0
  M.mostrar()
end

function M.desativar()
  -- (os km em serviço ainda não pagos, e a carreira guardada)
  if km_pendente > 0 then
    ganhar("servico", km_pendente * (cfg.onibus_por_km or 3.5))
    km_pendente = 0
  end
  salvar()
  ligado = false
  servico = nil
  ui.remove(PAINEL)
end

function M.remarcar() end

function M.clique(elemento)
  if elemento == "recolher" then compacto = not compacto end
  M.mostrar()
end

function M.atalho() end

function M.batida() end

--- Os eventos da linha (main.lua os repassa).
function M.evento(nome, a, b, c, d)
  if not ligado then return end
  if nome == "stop_arrive" then
    local atraso = tonumber(d)
    if servico and atraso and atraso >= -60 and atraso <= 180 then
      hoje.paradas = hoje.paradas + 1
      carreira.paradas = carreira.paradas + 1
      ganhar("pontualidade", cfg.onibus_pontualidade or 1.5)
      salvar()
    end
  elseif nome == "stops_skipped" then
    local n = math.max(1, math.floor(tonumber(a) or 1))
    if servico then
      local v = 10 * n
      E.multa(v, string.format("%d parada(s) pulada(s)", n))
      avisar(string.format("Parada pulada: multa de %s", C.reais(v)), "wrong_location", "#C62828")
    end
  elseif nome == "trip_done" then
    if b == "arrived" then
      local nota = ((tonumber(c) or 100) + (tonumber(d) or 100)) / 200
      local v = (cfg.onibus_viagem or 20) * math.max(0, math.min(1, nota))
      hoje.viagens = hoje.viagens + 1
      carreira.viagens = carreira.viagens + 1
      ganhar("pontualidade", v, "Viagem concluída")
      salvar()
      avisar(string.format("Viagem concluída: direção e conforto %.0f%%  ·  +%s", nota * 100, C.reais(v)), "flag", "#2E7D32", 7)
    end
  elseif nome == "pedestrian" then
    local n = math.max(1, math.floor(tonumber(a) or 1))
    local v = 1500 * n
    E.multa(v, "Atropelamento")
    avisar("Atropelamento: indenização de " .. C.reais(v), "personal_injury", "#C62828", 8)
  elseif nome == "duty" then
    servico = ler_servico()
  end
  M.mostrar()
end

function M.quadro(dt)
  conferir = conferir + dt
  if conferir >= 1 then
    conferir = 0
    servico = ler_servico()
  end
  if servico then
    local d = math.abs(omsi.speed() or 0) / 3.6 * dt / 1000
    if d < 0.2 then
      km_pendente = km_pendente + d
      hoje.km = hoje.km + d
      carreira.km = carreira.km + d
    end
    if km_pendente >= 0.5 then
      ganhar("servico", km_pendente * (cfg.onibus_por_km or 3.5))
      km_pendente = 0
      salvar()
    end
  end
  local dinheiro = ler_vendas()
  if dinheiro then
    if vendas and dinheiro > vendas then
      ganhar("passagens", (dinheiro - vendas) * (cfg.onibus_passagens or 100) / 100)
      salvar()
    end
    vendas = dinheiro
  end
  acumulado = acumulado + dt
  if acumulado >= 0.5 then
    acumulado = 0
    M.mostrar()
  end
end

--- O celular fica com o navegador do jogo (as linhas têm o seu).
function M.app()
  return nil
end

function M.resumo()
  return string.format("%d viagens · %.0f km em serviço · %s", carreira.viagens, carreira.km, C.reais(carreira.ganhos))
end

function M.estado()
  return servico and "em_servico" or "livre"
end

function M.carreira()
  return carreira
end

return M
