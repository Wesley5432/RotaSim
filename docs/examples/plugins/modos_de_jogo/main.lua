-- plugins/modos_de_jogo/main.lua: novas maneiras de jogar o RotaSim (e o openOMSI).
--
-- Escolha o modo no menu de pausa (Esc → "Modos de jogo") ou com Ctrl+Shift+J:
--
--   Ônibus              o jogo de sempre: o plugin fica quieto
--   Motorista de App    corridas por aplicativo, com nota, preço dinâmico e gorjeta (uber.lua)
--   Caminhoneiro        fretes com carga, peso, prazo, tacógrafo e fiscalização (caminhao.lua)
--
-- Os dois modos usam as paradas e os pontos de início do mapa como pontos de embarque e de
-- carga, e dividem a mesma carteira. Atalhos: Ctrl+Shift+A aceita (corrida ou o primeiro
-- frete), Ctrl+Shift+X recusa ou cancela. F10 dá o mouse aos painéis; os botões também
-- respondem a um clique sem ele.
--
-- Multiplayer (LAN ou servidor): os jogadores com o plugin veem o modo e os ganhos uns dos
-- outros no menu de modos; as corridas de app são disputadas entre os motoristas perto do
-- embarque, e os caminhoneiros podem rodar em comboio (rede.lua).

local C = require("comum")
local R = require("rede")
local celular = require("celular")
local ui = omsi.ui

local cfg = omsi.plugin.settings({
  { key = "celular", type = "bool", label = "Celular com GPS no navegador (Shift+N)", default = true },
  { key = "marcadores", type = "bool", label = "Colunas de luz nos pontos de embarque e entrega", default = true },
  { key = "uber_intervalo", type = "number", label = "App: segundos entre pedidos (média)", default = 45, min = 10, max = 300, step = 5 },
  { key = "uber_tempo_aceite", type = "number", label = "App: segundos para aceitar", default = 20, min = 5, max = 60, step = 5 },
  { key = "uber_bandeirada", type = "number", label = "App: tarifa base (R$)", default = 4, min = 0, max = 20, step = 0.5 },
  { key = "uber_por_km", type = "number", label = "App: por km (R$)", default = 1.8, min = 0, max = 10, step = 0.1 },
  { key = "uber_por_min", type = "number", label = "App: por minuto (R$)", default = 0.35, min = 0, max = 3, step = 0.05 },
  { key = "uber_taxa", type = "number", label = "App: taxa do aplicativo (%)", default = 25, min = 0, max = 50, step = 1 },
  { key = "uber_custo_km", type = "number", label = "Economia: custo operacional do App por km (R$)", default = 0.65, min = 0, max = 5, step = 0.05 },
  { key = "peso_fisico", type = "bool", label = "Fretes: a carga pesa no veículo", default = true },
  { key = "frete_base", type = "number", label = "Fretes: valor base (R$)", default = 120, min = 0, max = 1000, step = 10 },
  { key = "frete_por_km", type = "number", label = "Fretes: por km (R$)", default = 9, min = 0, max = 50, step = 0.5 },
  { key = "frete_custo_km", type = "number", label = "Economia: custo operacional do caminhão por km (R$)", default = 2.2, min = 0, max = 10, step = 0.1 },
  { key = "multa_media", type = "number", label = "Multa média (R$)", default = 130.16, min = 0, max = 1000, step = 0.01 },
  { key = "multa_grave", type = "number", label = "Multa grave (R$)", default = 195.23, min = 0, max = 1000, step = 0.01 },
  { key = "anunciar_chat", type = "bool", label = "Multiplayer: anunciar corridas e entregas no chat", default = false },
}, "Modos de jogo")

local MODOS = {
  { id = "onibus", nome = "Ônibus", icone = "directions_bus", cor = "#F47F30",
    texto = "O jogo de sempre: linhas, horários e passageiros." },
  { id = "uber", nome = "Motorista de App", icone = "directions_car", cor = "#1DB954",
    texto = "Fique online, aceite corridas, busque e leve passageiros. Dirija macio: a nota depende do conforto." },
  { id = "caminhao", nome = "Caminhoneiro", icone = "inventory_2", cor = "#F57C00",
    texto = "Pegue fretes, carregue, cumpra o prazo. A carga pesa, quebra e tem regras; o tacógrafo conta as horas." },
}

local modulos = {
  uber = require("uber"),
  caminhao = require("caminhao"),
}

local modo = omsi.storage.get("modo") or "onibus"
if not modulos[modo] then modo = "onibus" end
local ativo = nil -- o módulo do modo que está rodando
local seletor_aberto = false
local economia_aberta = false
local fechar_seletor

local function aplicar_cfg()
  C.marcadores_ligados = cfg.marcadores
  celular.ligado = cfg.celular
  R.anunciar = cfg.anunciar_chat
  for _, m in pairs(modulos) do m.configurar(cfg) end
end
aplicar_cfg()

R.definir_status(function()
  local u, c = modulos.uber.carreira(), modulos.caminhao.carreira()
  local estado = ativo and ativo.estado() or (omsi.has_vehicle() and "dirigindo" or "a_pe")
  return modo, estado, u.corridas > 0 and u.estrelas / u.corridas or 5,
    u.ganhos - (u.custos or 0) + c.ganhos - (c.custos or 0), u.corridas, c.fretes
end)

local function iniciar()
  if ativo then return end
  local m = modulos[modo]
  if m and omsi.has_vehicle() then
    ativo = m
    m.ativar()
  end
end

local function parar()
  if ativo then
    ativo.desativar()
    ativo = nil
  end
  celular.atualizar(nil)
end

-- ---------------------------------------------------------------------------------------
-- O seletor de modo

local function seletor()
  local filhos = {
    { type = "row", children = {
      { type = "icon", name = "sports_esports", color = "#F47F30" },
      { type = "text", text = "Modos de jogo", size = 18, weight = "bold", grow = true },
      { type = "badge", text = C.reais(C.saldo()), color = "#2E7D32" },
    } },
    { type = "text", text = "Como você quer jogar agora?", color = "#C8C8C8" },
  }
  for _, m in ipairs(MODOS) do
    local escolhido = m.id == modo
    local resumo = modulos[m.id] and modulos[m.id].resumo() or nil
    local caixa = {
      { type = "row", children = {
        { type = "icon", name = m.icone, size = 26, color = m.cor },
        { type = "text", text = m.nome, size = 16, weight = "bold", grow = true },
        escolhido and { type = "badge", text = "ATUAL", color = m.cor } or { type = "space", size = 0 },
      } },
      { type = "text", text = m.texto, size = 13 },
    }
    if resumo then caixa[#caixa + 1] = { type = "text", text = resumo, size = 12, color = "#9E9E9E" } end
    caixa[#caixa + 1] = { type = "button", id = "modo_" .. m.id, text = escolhido and "Continuar" or ("Jogar como " .. m.nome), icon = escolhido and "play_arrow" or "chevron_right" }
    filhos[#filhos + 1] = { type = "box", color = m.cor, children = caixa }
  end
  if R.ativo() then
    local nomes = { onibus = "Ônibus", uber = "App", caminhao = "Caminhão" }
    local linhas = {}
    local _, meu_nome = R.eu()
    local u, c = modulos.uber.carreira(), modulos.caminhao.carreira()
    local todos = { { nome = (meu_nome or "Você") .. " (você)", modo = modo, ganhos = u.ganhos - (u.custos or 0) + c.ganhos - (c.custos or 0), corridas = u.corridas, fretes = c.fretes } }
    for _, j in ipairs(R.ranking()) do todos[#todos + 1] = j end
    table.sort(todos, function(a, b) return a.ganhos > b.ganhos end)
    for i, j in ipairs(todos) do
      if i > 8 then break end
      linhas[#linhas + 1] = { string.format("%d. %s", i, j.nome), nomes[j.modo] or "-",
        string.format("%d / %d", j.corridas or 0, j.fretes or 0), C.reais(j.ganhos) }
    end
    filhos[#filhos + 1] = { type = "text", text = "Na sessão", weight = "bold" }
    filhos[#filhos + 1] = { type = "table", columns = { "Jogador", "Modo", "Corridas / fretes", "Resultado" }, widths = { 3, 2, 2, 2 }, rows = linhas }
  end
  filhos[#filhos + 1] = { type = "row", children = {
    { type = "button", id = "economia", text = "Carreira / Economia", icon = "account_balance_wallet", grow = true },
    { type = "button", id = "config", text = "Configurações", icon = "settings", grow = true },
    { type = "button", id = "fechar", text = "Fechar", icon = "close", grow = true },
  } }
  filhos[#filhos + 1] = { type = "text", text = "Ctrl+Shift+J abre este menu · Ctrl+Shift+A aceita · Ctrl+Shift+X recusa", size = 11, color = "#9E9E9E", align = "center" }
  return { anchor = "center", width = 460, accent = "#F47F30", children = filhos }
end

local function painel_economia()
  local p = C.perfil()
  local u, c = modulos.uber.carreira(), modulos.caminhao.carreira()
  local linhas = {}
  for _, item in ipairs(C.extrato(8)) do
    linhas[#linhas + 1] = {
      item.categoria or "Movimento",
      C.reais(item.valor or 0),
      C.reais(item.saldo or 0),
    }
  end
  if #linhas == 0 then linhas[1] = { "Sem movimentações", "—", C.reais(C.saldo()) } end
  return { anchor = "center", width = 500, accent = "#F47F30", children = {
    { type = "row", children = {
      { type = "icon", name = "account_balance_wallet", size = 26, color = "#2E7D32" },
      { type = "text", text = "Carreira e economia", size = 18, weight = "bold", grow = true },
      { type = "badge", text = "Nível " .. p.nivel, color = "#F47F30" },
    } },
    { type = "text", text = "Saldo disponível: " .. C.reais(C.saldo()), size = 17, weight = "bold", color = "#81C784" },
    { type = "text", text = string.format("Experiência: %d / %d XP · Reputação: %d/100", p.progresso, p.necessario, p.reputacao), size = 13 },
    { type = "bar", value = p.progresso / p.necessario, color = "#F47F30" },
    { type = "row", children = {
      { type = "box", grow = true, children = {
        { type = "text", text = "Receitas", color = "#9E9E9E", size = 12 },
        { type = "text", text = C.reais(p.receita), weight = "bold", color = "#81C784" },
      } },
      { type = "box", grow = true, children = {
        { type = "text", text = "Despesas e multas", color = "#9E9E9E", size = 12 },
        { type = "text", text = C.reais(p.despesas), weight = "bold", color = "#EF9A9A" },
      } },
      { type = "box", grow = true, children = {
        { type = "text", text = "Resultado", color = "#9E9E9E", size = 12 },
        { type = "text", text = C.reais(p.lucro), weight = "bold" },
      } },
    } },
    { type = "text", text = string.format("Motorista de app: %d corridas · nota %.2f · líquido %s", u.corridas, u.corridas > 0 and u.estrelas / u.corridas or 5, C.reais(u.ganhos - (u.custos or 0))), weight = "medium" },
    { type = "text", text = string.format("Caminhoneiro: %d fretes · %.1f t · líquido %s · %d multas", c.fretes, c.toneladas, C.reais(c.ganhos - (c.custos or 0)), c.multas), weight = "medium" },
    { type = "text", text = "Extrato recente", weight = "bold" },
    { type = "table", columns = { "Movimento", "Valor", "Saldo após" }, widths = { 4, 2, 2 }, rows = linhas },
    { type = "text", text = "A carteira, a experiência e a reputação são compartilhadas entre as duas profissões.", size = 11, color = "#9E9E9E" },
    { type = "row", children = {
      { type = "button", id = "economia_fechar", text = "Voltar", icon = "arrow_back", grow = true },
    } },
  } }
end

local function abrir_economia()
  fechar_seletor()
  economia_aberta = true
  ui.set("economia", painel_economia())
  ui.focus(true)
end

local function fechar_economia()
  if not economia_aberta then return end
  economia_aberta = false
  ui.remove("economia")
  ui.focus(false)
end

local function abrir_seletor()
  seletor_aberto = true
  ui.set("seletor", seletor())
  ui.focus(true)
end

fechar_seletor = function()
  if not seletor_aberto then return end
  seletor_aberto = false
  ui.remove("seletor")
  ui.focus(false)
end

local function escolher(id)
  local nome = id
  for _, m in ipairs(MODOS) do if m.id == id then nome = m.nome end end
  if id ~= modo then
    parar()
    modo = id
    omsi.storage.set("modo", modo)
    ui.toast("Modo: " .. nome, { title = "Modos de jogo", icon = "sports_esports", color = "#F47F30" })
  end
  fechar_seletor()
  iniciar()
  R.status()
end

-- ---------------------------------------------------------------------------------------
-- Eventos

pcall(ui.set_menu_item, "modos", "Modos de jogo", "sports_esports")

omsi.on("menu_item", function(id)
  if id == "modos" then abrir_seletor() end
end)

omsi.input.hotkey("Ctrl+Shift+KeyJ", function()
  if seletor_aberto then fechar_seletor() else abrir_seletor() end
end)
omsi.input.hotkey("Ctrl+Shift+KeyA", function() if ativo then ativo.atalho("sim") end end)
omsi.input.hotkey("Ctrl+Shift+KeyX", function() if ativo then ativo.atalho("nao") end end)

omsi.on("ui_click", function(painel, elemento)
  if painel == "seletor" then
    if elemento == "fechar" then fechar_seletor()
    elseif elemento == "economia" then abrir_economia()
    elseif elemento == "config" then fechar_seletor(); omsi.plugin.show_settings(true)
    elseif elemento and elemento:match("^modo_") then escolher(elemento:sub(6)) end
  elseif painel == "economia" then
    if elemento == "economia_fechar" then fechar_economia() end
  elseif ativo and (painel == ativo.id or painel == celular.PAINEL) then
    ativo.clique(elemento)
    celular.atualizar(ativo)
  end
end)

omsi.on("ui_focus", function(foco)
  if not foco then
    if seletor_aberto then
      seletor_aberto = false
      ui.remove("seletor")
    end
    if economia_aberta then
      economia_aberta = false
      ui.remove("economia")
    end
  end
end)

omsi.on("vehicle", function(nome)
  if nome then
    iniciar()
  else
    parar()
  end
end)

omsi.on("lan_message", function(de, texto)
  R.receber(de, texto)
  if seletor_aberto then ui.set("seletor", seletor()) end
end)

omsi.on("lan_join", function()
  R.status(true)
end)

omsi.on("lan_leave", function(id)
  R.saiu(id)
end)

omsi.on("crash", function(kj)
  if ativo then ativo.batida(kj or 0) end
end)

omsi.on("setting", function(chave, valor)
  cfg[chave] = valor
  aplicar_cfg()
  if chave == "celular" then celular.atualizar(ativo) end
  if chave == "marcadores" then
    for _, m in pairs(modulos) do m.remarcar() end
  end
end)

omsi.on("frame", function(dt)
  if not ativo then return end
  ativo.quadro(dt) -- (segundos de jogo: andam mais rápido com o tempo acelerado)
  if ativo and ativo.fisica then ativo.fisica(dt) end
end)

-- o celular: duas vezes por segundo
omsi.every(0.5, function()
  celular.atualizar(ativo)
end)

omsi.every(5, function()
  if ativo then C.coletar_lugares() end
  R.status()
end)

omsi.every(20, function()
  R.status(true) -- (quem entrou há pouco também fica sabendo)
end)

omsi.on("stop", function()
  parar()
  if economia_aberta then ui.remove("economia"); economia_aberta = false end
end)

-- (um modo escolhido numa sessão anterior volta sozinho)
if modo ~= "onibus" then
  iniciar()
  if ativo then
    ui.toast("Modo " .. ativo.nome .. ". Ctrl+Shift+J troca de modo.", { title = "Modos de jogo", icon = "sports_esports", color = ativo.cor })
  end
end

-- (os outros jogadores com o plugin ficam sabendo o que este joga, já no primeiro quadro)
omsi.after(0.1, function() R.status(true) end)
