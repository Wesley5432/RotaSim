-- plugins/economia/main.lua: a economia oficial do RotaSim (e do openOMSI).
--
-- Uma carteira só para todos os modos de transporte:
--
--   Ônibus, trólebus, bonde, trem e metrô
--       cada passageiro que embarca rende a tarifa do modo (a passagem média, já contando
--       quem tem passe e o subsídio); rodar custa por km (combustível ou energia); viagem
--       cumprida rende um bônus pela condução e pelo conforto; atraso grande, abastecimento,
--       reparo e batida custam.
--   Motorista de App (Uber) e Caminhoneiro
--       quem paga é o plugin modos_de_jogo, na carteira dele; cada pagamento ou multa de lá
--       chega aqui por mensagem entre plugins e entra neste mesmo livro-caixa, sem contar
--       duas vezes. Sem o modos_de_jogo instalado, esses dois modos simplesmente não têm
--       movimento — o resto funciona igual.
--
-- O modo do veículo vem de omsi.vehicle_transport() (o que o arquivo do veículo declara,
-- ou o que a forma dele diz: ver docs/TRANSPORT_MODES.md). Num jogo antigo, sem essa
-- função, um veículo sobre trilhos (omsi.bus.track) entra como "sobre trilhos" e usa a
-- tarifa e o custo do trem.
--
-- Painel: Ctrl+Shift+E mostra e esconde; também está no menu de pausa (Esc → "Economia").
-- Tarifas, custos e multas ficam nas configurações do plugin. O saldo e o histórico por
-- modo ficam guardados entre as sessões, no armazenamento do plugin.

local ui = omsi.ui

local cfg = omsi.plugin.settings({
  { key = "tarifa_onibus", type = "number", label = "Tarifa por passageiro: ônibus (R$)", default = 5, min = 0, max = 50, step = 0.5 },
  { key = "tarifa_trolebus", type = "number", label = "Tarifa por passageiro: trólebus (R$)", default = 5, min = 0, max = 50, step = 0.5 },
  { key = "tarifa_bonde", type = "number", label = "Tarifa por passageiro: bonde (R$)", default = 6, min = 0, max = 50, step = 0.5 },
  { key = "tarifa_trem", type = "number", label = "Tarifa por passageiro: trem (R$)", default = 8, min = 0, max = 50, step = 0.5 },
  { key = "tarifa_metro", type = "number", label = "Tarifa por passageiro: metrô (R$)", default = 6, min = 0, max = 50, step = 0.5 },
  { key = "custo_km_onibus", type = "number", label = "Custo por km: ônibus (R$)", default = 1.2, min = 0, max = 20, step = 0.1 },
  { key = "custo_km_trolebus", type = "number", label = "Custo por km: trólebus (R$)", default = 0.9, min = 0, max = 20, step = 0.1 },
  { key = "custo_km_bonde", type = "number", label = "Custo por km: bonde (R$)", default = 1.5, min = 0, max = 20, step = 0.1 },
  { key = "custo_km_trem", type = "number", label = "Custo por km: trem (R$)", default = 3, min = 0, max = 20, step = 0.1 },
  { key = "custo_km_metro", type = "number", label = "Custo por km: metrô (R$)", default = 2.5, min = 0, max = 20, step = 0.1 },
  { key = "bonus_viagem", type = "number", label = "Bônus máximo por viagem cumprida (R$)", default = 20, min = 0, max = 200, step = 1 },
  { key = "multa_minuto_atraso", type = "number", label = "Multa por minuto de atraso além de 3 min (R$)", default = 2, min = 0, max = 50, step = 0.5 },
  { key = "preco_litro", type = "number", label = "Preço do litro no abastecimento (R$)", default = 6, min = 0, max = 30, step = 0.1 },
  { key = "custo_reparo_min", type = "number", label = "Custo do reparo por minuto (R$)", default = 5, min = 0, max = 100, step = 1 },
  { key = "avisos", type = "bool", label = "Avisos de viagem, multa e serviço", default = true },
}, "Economia")

-- Os modos do livro-caixa, na ordem do painel. `tarifa` e `custo_km` são as chaves das
-- configurações; Uber e caminhão não têm tarifa aqui porque quem cobra é o modos_de_jogo.
local MODOS = {
  { id = "onibus", nome = "Ônibus", icone = "directions_bus", cor = "#F47F30" },
  { id = "trolebus", nome = "Trólebus", icone = "directions_bus", cor = "#8E24AA" },
  { id = "bonde", nome = "Bonde", icone = "tram", cor = "#00897B" },
  { id = "trem", nome = "Trem", icone = "train", cor = "#3949AB" },
  { id = "metro", nome = "Metrô", icone = "subway", cor = "#C62828" },
  { id = "uber", nome = "Motorista de App", icone = "directions_car", cor = "#1DB954" },
  { id = "caminhao", nome = "Caminhoneiro", icone = "inventory_2", cor = "#F57C00" },
}
local MODO_POR_ID = {}
for _, m in ipairs(MODOS) do MODO_POR_ID[m.id] = m end

-- ---------------------------------------------------------------------------------------
-- Dinheiro

--- "R$ 1.234,50" (o mesmo formato brasileiro do modos_de_jogo).
local function reais(v)
  v = tonumber(v) or 0
  local neg = v < 0
  local centavos = math.floor(math.abs(v) * 100 + 0.5)
  local inteiro = tostring(centavos // 100)
  local milhar = inteiro:reverse():gsub("(%d%d%d)", "%1."):reverse():gsub("^%.", "")
  return string.format("%sR$ %s,%02d", neg and "-" or "", milhar, centavos % 100)
end

local function modo_vazio()
  return { receita = 0, custos = 0, passageiros = 0, bilhetes = 0, viagens = 0, km = 0 }
end

local livro = omsi.storage.get("livro") or { saldo = 0, modos = {} }
livro.saldo = tonumber(livro.saldo) or 0
livro.modos = type(livro.modos) == "table" and livro.modos or {}
for _, m in ipairs(MODOS) do
  local guardado = livro.modos[m.id]
  local novo = modo_vazio()
  if type(guardado) == "table" then
    for k in pairs(novo) do novo[k] = tonumber(guardado[k]) or 0 end
  end
  livro.modos[m.id] = novo
end

local hoje = { receita = 0, custos = 0 }
local viagem = { receita = 0, custos = 0, passageiros = 0, km = 0 }
local sujo = false

local function salvar()
  if not sujo then return end
  sujo = false
  omsi.storage.set("livro", livro)
end

--- Dinheiro é centavo: arredonda para não guardar dízima de custo por km no livro.
local function centavos(v)
  return math.floor(math.abs(v) * 100 + 0.5) / 100 * (v < 0 and -1 or 1)
end

--- Um movimento no livro-caixa: positivo é receita, negativo é custo.
local function movimento(valor, modo)
  valor = centavos(tonumber(valor) or 0)
  if valor == 0 or not MODO_POR_ID[modo] then return end
  livro.saldo = centavos(livro.saldo + valor)
  local conta = livro.modos[modo]
  if valor > 0 then
    conta.receita = conta.receita + valor
    hoje.receita = hoje.receita + valor
    viagem.receita = viagem.receita + valor
  else
    conta.custos = conta.custos - valor
    hoje.custos = hoje.custos - valor
    viagem.custos = viagem.custos - valor
  end
  sujo = true
end

-- ---------------------------------------------------------------------------------------
-- O modo do veículo agora

--- "onibus", "trolebus", "bonde", "trem" ou "metro"; nil a pé ou sem veículo.
--- Um veículo de dois modos (trólebus também é ônibus) entra pelo modo mais específico.
local function modo_atual()
  if not omsi.has_vehicle() then return nil end
  if omsi.vehicle_transport then
    local tem = {}
    for _, m in ipairs(omsi.vehicle_transport() or {}) do tem[m] = true end
    if tem.metro then return "metro" end
    if tem.railway then return "trem" end
    if tem.tram then return "bonde" end
    if tem.trolleybus then return "trolebus" end
    if tem.bus then return "onibus" end
    return nil
  end
  -- Jogo antigo, sem vehicle_transport: sobre trilhos usa a tabela do trem.
  if omsi.bus and omsi.bus.track and omsi.bus.track() then return "trem" end
  return "onibus"
end

local function tarifa(modo)
  return cfg["tarifa_" .. modo] or 0
end

local function custo_km(modo)
  return cfg["custo_km_" .. modo] or 0
end

-- ---------------------------------------------------------------------------------------
-- Painel

local mostrado = true

local function painel()
  local modo = modo_atual()
  local filhos = {
    { type = "row", children = {
      { type = "icon", name = "payments", color = "#2E7D32" },
      { type = "text", text = "Economia", size = 16, weight = "bold", grow = true },
      { type = "badge", id = "saldo", text = reais(livro.saldo), color = livro.saldo >= 0 and "#2E7D32" or "#C62828" },
    } },
    { type = "text", text = modo and ("Agora: " .. MODO_POR_ID[modo].nome ..
      " · tarifa " .. reais(tarifa(modo)) .. " · custo " .. reais(custo_km(modo)) .. "/km")
      or "Sem veículo: entre num ônibus, bonde, trem ou metrô.", size = 12, color = "#C8C8C8" },
    { type = "row", align = "between", children = {
      { type = "text", text = "Hoje: receita" }, { type = "text", text = reais(hoje.receita), weight = "bold" } } },
    { type = "row", align = "between", children = {
      { type = "text", text = "Hoje: custos" }, { type = "text", text = reais(hoje.custos), weight = "bold" } } },
    { type = "row", align = "between", children = {
      { type = "text", text = "Hoje: líquido" },
      { type = "text", text = reais(hoje.receita - hoje.custos), weight = "bold" } } },
  }
  local linhas = {}
  for _, m in ipairs(MODOS) do
    local c = livro.modos[m.id]
    if c.receita > 0 or c.custos > 0 or c.passageiros > 0 or c.viagens > 0 or c.km > 0 then
      linhas[#linhas + 1] = {
        m.nome,
        reais(c.receita - c.custos),
        string.format("%d", c.passageiros),
        string.format("%d", c.viagens),
        string.format("%.0f", c.km),
      }
    end
  end
  if #linhas > 0 then
    filhos[#filhos + 1] = { type = "divider" }
    filhos[#filhos + 1] = { type = "table", id = "modos",
      columns = { "Modo", "Líquido", "Passag.", "Viagens", "Km" },
      widths = { 3, 2, 1, 1, 1 }, rows = linhas }
  else
    filhos[#filhos + 1] = { type = "text", size = 12, color = "#9E9E9E",
      text = "Nenhum movimento ainda. Leve passageiros, cumpra uma viagem, ou jogue de app/caminhoneiro com o modos_de_jogo." }
  end
  filhos[#filhos + 1] = { type = "row", children = {
    { type = "button", id = "config", text = "Tarifas e custos", icon = "settings", grow = true },
    { type = "button", id = "fechar", text = "Fechar", icon = "close", grow = true },
  } }
  filhos[#filhos + 1] = { type = "text", text = "Ctrl+Shift+E mostra e esconde este painel",
    size = 11, color = "#9E9E9E", align = "center" }
  return { anchor = "right", x = 16, y = 0, width = 380, accent = "#2E7D32", draggable = true, children = filhos }
end

local function atualizar()
  if mostrado then ui.set("economia", painel()) end
end

local function avisar(texto, icone, cor)
  if cfg.avisos then
    ui.toast(texto, { title = "Economia", icon = icone or "payments", color = cor or "#2E7D32" })
  end
end

-- ---------------------------------------------------------------------------------------
-- Receita: passageiros e viagens dos modos de linha

-- Cada embarque rende a tarifa do modo. O bilhete vendido na catraca (ticket_sold) é só
-- contado, sem somar o preço de novo: a tarifa já é a passagem média de quem embarca,
-- incluindo passe e subsídio — somar os dois contaria o mesmo passageiro duas vezes.
omsi.on("passenger_board", function(quantos)
  local modo = modo_atual()
  if not modo or not quantos or quantos <= 0 then return end
  livro.modos[modo].passageiros = livro.modos[modo].passageiros + quantos
  viagem.passageiros = viagem.passageiros + quantos
  movimento(quantos * tarifa(modo), modo)
  atualizar()
end)

omsi.on("ticket_sold", function()
  local modo = modo_atual()
  if modo then
    livro.modos[modo].bilhetes = livro.modos[modo].bilhetes + 1
    sujo = true
  end
end)

omsi.on("trip_start", function()
  viagem = { receita = 0, custos = 0, passageiros = 0, km = 0 }
end)

omsi.on("trip_done", function(viagem_n, como, conducao, conforto)
  local modo = modo_atual()
  if not modo then return end
  livro.modos[modo].viagens = livro.modos[modo].viagens + 1
  local bonus = 0
  if como == "arrived" then
    bonus = cfg.bonus_viagem * ((tonumber(conducao) or 0) + (tonumber(conforto) or 0)) / 200
    movimento(bonus, modo)
  end
  local liquido = viagem.receita - viagem.custos
  avisar(string.format("Viagem %d (%s): %s · %d passageiros · %.1f km · saldo %s",
    viagem_n or 0, MODO_POR_ID[modo].nome, reais(liquido), viagem.passageiros, viagem.km,
    reais(livro.saldo)), "payments", liquido >= 0 and "#2E7D32" or "#C62828")
  viagem = { receita = 0, custos = 0, passageiros = 0, km = 0 }
  salvar()
  atualizar()
end)

-- Atraso grande na saída do ponto vira multa da operadora (3 minutos de tolerância).
omsi.on("stop_depart", function(_, _, _, atraso)
  local modo = modo_atual()
  atraso = tonumber(atraso) or 0
  if not modo or atraso <= 180 or cfg.multa_minuto_atraso <= 0 then return end
  local multa = math.min(50, (atraso - 180) / 60 * cfg.multa_minuto_atraso)
  movimento(-multa, modo)
  avisar(string.format("Atraso de %.0f min: multa de %s", atraso / 60, reais(multa)),
    "warning", "#C62828")
  salvar()
  atualizar()
end)

-- ---------------------------------------------------------------------------------------
-- Custos: rodar, abastecer, reparar, bater

-- A distância vem da posição, uma vez por segundo. Salto grande é teleporte ou troca de
-- veículo, não rodagem: não cobra. O custo entra fracionado, sem esperar o fim da viagem.
local ultimo_x, ultimo_y = nil, nil
omsi.every(1, function()
  local modo = modo_atual()
  local x, y = omsi.position()
  if not (modo and x and y) then
    ultimo_x, ultimo_y = nil, nil
    return
  end
  if ultimo_x then
    local dx, dy = x - ultimo_x, y - ultimo_y
    local metros = math.sqrt(dx * dx + dy * dy)
    if metros > 0 and metros < 500 then
      local km = metros / 1000
      livro.modos[modo].km = livro.modos[modo].km + km
      viagem.km = viagem.km + km
      movimento(-km * custo_km(modo), modo)
    end
  end
  ultimo_x, ultimo_y = x, y
  atualizar()
end)

omsi.on("service", function(tipo, _, quantidade)
  local modo = modo_atual()
  quantidade = tonumber(quantidade) or 0
  if not modo or quantidade <= 0 then return end
  if tipo == "refuel" then
    local custo = quantidade * cfg.preco_litro
    movimento(-custo, modo)
    avisar(string.format("Abastecimento: %.0f L · %s", quantidade, reais(custo)), "local_gas_station", "#C62828")
  elseif tipo == "repair" then
    local custo = quantidade * cfg.custo_reparo_min
    movimento(-custo, modo)
    avisar(string.format("Reparo: %.0f min · %s", quantidade, reais(custo)), "build", "#C62828")
  else
    return
  end
  salvar()
  atualizar()
end)

omsi.on("crash", function(kj)
  local modo = modo_atual()
  if not modo then return end
  local custo = math.min(50, (tonumber(kj) or 0) / 10)
  movimento(-custo, modo)
  avisar("Batida: -" .. reais(custo), "warning", "#C62828")
  salvar()
  atualizar()
end)

-- ---------------------------------------------------------------------------------------
-- Uber e caminhão: o modos_de_jogo avisa cada movimento da carteira dele

omsi.on("message", function(de, topico, dados)
  if topico ~= "economia_movimento" or type(dados) ~= "table" then return end
  local modo = dados.modo
  if modo ~= "uber" and modo ~= "caminhao" then return end
  movimento(tonumber(dados.valor) or 0, modo)
  salvar()
  atualizar()
end)

-- ---------------------------------------------------------------------------------------
-- Painel, menu e configurações

pcall(ui.set_menu_item, "economia", "Economia", "payments")

omsi.on("menu_item", function(id)
  if id ~= "economia" then return end
  mostrado = not mostrado
  if mostrado then atualizar() else ui.remove("economia") end
end)

omsi.input.hotkey("Ctrl+Shift+KeyE", function()
  mostrado = not mostrado
  if mostrado then atualizar() else ui.remove("economia") end
end)

omsi.on("ui_click", function(painel_id, elemento)
  if painel_id ~= "economia" then return end
  if elemento == "fechar" then
    mostrado = false
    ui.remove("economia")
  elseif elemento == "config" then
    omsi.plugin.show_settings(true)
  end
end)

omsi.on("vehicle", function()
  ultimo_x, ultimo_y = nil, nil
  atualizar()
end)

omsi.on("setting", function(chave, valor)
  cfg[chave] = valor
  atualizar()
end)

omsi.every(10, salvar)
omsi.on("stop", salvar)
atualizar()
