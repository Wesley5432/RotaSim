-- plugins/modos_de_jogo/caminhao.lua: o modo Caminhoneiro.
--
-- Escolha um frete no quadro: a carga, o peso, de onde a onde, o pagamento e o prazo.
-- Vá até a coluna laranja, pare e puxe o freio de mão para carregar; leve a carga até a
-- coluna roxa e descarregue do mesmo jeito. Com a carga, o veículo fica mais pesado:
-- arranca e freia mais devagar. Carga frágil sofre com trancos, carga perigosa não pode
-- correr, batidas estragam qualquer carga, e a fiscalização multa quem passa do limite.
-- O tacógrafo conta as horas ao volante: depois de 5h30 seguidas é preciso parar 30 min.

local C = require("comum")
local ui = omsi.ui

local M = { id = "caminhao", nome = "Caminhoneiro", icone = "inventory_2", cor = "#F57C00" }

local PAINEL = "caminhao"
local LARANJA, ROXO = { 1.0, 0.55, 0.1 }, { 0.65, 0.3, 1.0 }
local RAIO = 30
local DIRECAO_MAX = 5.5 * 3600 -- Lei 13.103: 5h30 de direção contínua
local DESCANSO = 30 * 60

local CARGAS = {
  { nome = "Soja a granel", peso = { 8, 14 }, taxa = 1.0 },
  { nome = "Eletrônicos", peso = { 2, 5 }, taxa = 1.7, fragil = true },
  { nome = "Combustível", peso = { 10, 16 }, taxa = 1.6, perigosa = true },
  { nome = "Madeira serrada", peso = { 9, 15 }, taxa = 1.1 },
  { nome = "Frutas refrigeradas", peso = { 4, 9 }, taxa = 1.4, prazo = 0.7 },
  { nome = "Bebidas", peso = { 6, 12 }, taxa = 1.15, fragil = true },
  { nome = "Cimento", peso = { 10, 15 }, taxa = 1.0 },
  { nome = "Mudança residencial", peso = { 2, 4 }, taxa = 1.35, fragil = true },
  { nome = "Produtos químicos", peso = { 5, 10 }, taxa = 1.8, perigosa = true },
  { nome = "Encomendas", peso = { 1, 3 }, taxa = 1.25, prazo = 0.8 },
}

local cfg = {}
local carreira = omsi.storage.get("caminhao") or { fretes = 0, ganhos = 0, km = 0, toneladas = 0, multas = 0, atrasos = 0 }
local hoje = { fretes = 0, ganhos = 0 }

local estado = "livre" -- livre, coleta, carregando, entrega, descarregando
local quadro = {}      -- as ofertas do quadro de fretes
local quadro_idade = math.huge
local frete = nil
local relogio = 0
local tacografo = { direcao = 0, parado = 0, avisado = false }
local ultima_multa = -math.huge
local excesso = 0
local agora = 0 -- segundos de jogo desde que o modo começou

local function salvar()
  omsi.storage.set("caminhao", carreira)
end

local function avisar(texto, icone, cor, segundos)
  ui.toast(texto, { title = M.nome, icon = icone or M.icone, color = cor or M.cor, seconds = segundos or 5 })
end

local function mudar(novo)
  estado, relogio = novo, 0
end

local function limpar_marcadores()
  C.desmarcar("frete_coleta")
  C.desmarcar("frete_entrega")
end

-- ---------------------------------------------------------------------------------------
-- O quadro de fretes

local function gerar_frete()
  local x, y = omsi.position()
  if not x then return nil end
  local carga = CARGAS[omsi.util.random(1, #CARGAS)]
  local origem = C.escolher_lugar(x, y, 100, 2500, nil, 40)
  if not origem then return nil end
  local destino = C.escolher_lugar(origem.x, origem.y, 1500, 8000, origem, 200)
  if not destino then return nil end
  local toneladas = omsi.util.random(carga.peso[1] * 10, carga.peso[2] * 10) / 10
  local km = C.dist(destino, origem.x, origem.y) * 1.35 / 1000
  local valor = (cfg.frete_base + km * cfg.frete_por_km * (1 + toneladas / 12)) * carga.taxa
  local carregar = 20 + toneladas * 4
  -- o prazo: a viagem a 35 km/h, com folga, mais carga e descarga e a ida até a coleta
  local ate_coleta = C.dist(origem, x, y) * 1.35 / 1000
  local prazo = ((km + ate_coleta) / 35 * 3600 * 1.6 + carregar * 2 + 600) * (carga.prazo or 1)
  return {
    carga = carga, toneladas = toneladas, origem = origem, destino = destino, km = km,
    valor = valor, prazo = prazo, carregar = carregar,
    integridade = 100, multas = 0, km_rodado = 0, decorrido = 0,
  }
end

local function encher_quadro()
  C.coletar_lugares()
  quadro = {}
  for _ = 1, 4 do
    local f = gerar_frete()
    if f then quadro[#quadro + 1] = f end
  end
  quadro_idade = 0
end

local function aceitar(i)
  local f = quadro[i]
  if not f or estado ~= "livre" then return end
  frete = f
  table.remove(quadro, i)
  mudar("coleta")
  C.marcar("frete_coleta", f.origem, LARANJA)
  avisar(string.format("Frete aceito: %.1f t de %s. Coleta em %s", f.toneladas, f.carga.nome, f.origem.nome), "check")
end

local function abandonar()
  if not frete then return end
  local multa = (estado == "entrega" or estado == "descarregando") and frete.valor * 0.25 or 0
  if multa > 0 then
    C.pagar(-multa)
    avisar("Frete abandonado. Multa contratual: " .. C.reais(multa), "warning", "#C62828")
  else
    avisar("Frete cancelado.", "close", "#757575")
  end
  limpar_marcadores()
  frete = nil
  mudar("livre")
end

local function entregar()
  local f = frete
  local valor = f.valor * (0.3 + 0.7 * f.integridade / 100)
  local notas = {}
  local atraso = f.decorrido - f.prazo
  if atraso > 0 then
    local corte = math.min(0.7, math.floor(atraso / 600 + 1) * 0.1)
    valor = valor * (1 - corte)
    notas[#notas + 1] = string.format("atraso de %s (-%d%%)", omsi.fmt.duration(atraso), math.floor(corte * 100))
    carreira.atrasos = carreira.atrasos + 1
  elseif -atraso > f.prazo * 0.25 then
    valor = valor * 1.1
    notas[#notas + 1] = "adiantado (+10%)"
  end
  if f.integridade < 100 then
    notas[#notas + 1] = string.format("carga %.0f%% inteira", f.integridade)
  end
  C.pagar(valor)
  carreira.fretes = carreira.fretes + 1
  carreira.ganhos = carreira.ganhos + valor
  carreira.km = carreira.km + f.km_rodado / 1000
  carreira.toneladas = carreira.toneladas + f.toneladas
  hoje.fretes, hoje.ganhos = hoje.fretes + 1, hoje.ganhos + valor
  salvar()
  local texto = string.format("%s entregue em %s: +%s", f.carga.nome, f.destino.nome, C.reais(valor))
  if #notas > 0 then texto = texto .. "\n" .. table.concat(notas, ", ") end
  avisar(texto, "emoji_events", "#2E7D32", 8)
  omsi.log(string.format("frete %s %.1f t: %.2f km, integridade %.0f, %.2f", f.carga.nome, f.toneladas, f.km_rodado / 1000, f.integridade, valor))
  limpar_marcadores()
  frete = nil
  mudar("livre")
  quadro_idade = math.huge -- ofertas novas a partir daqui
end

-- ---------------------------------------------------------------------------------------
-- O peso da carga

--- Com carga, o veículo responde como um mais pesado: a cada quadro tira uma parte da
--- aceleração (e da frenagem) ao longo dele, na proporção da carga para a massa dele.
local function peso_da_carga(dt)
  if not (cfg.peso_fisico and frete and estado == "entrega") then return end
  if omsi.speed() < 1 then return end
  local massa = omsi.bus.mass() or 12000
  local k = frete.toneladas * 1000 / massa
  local efeito = math.min(0.8, k / (1 + k)) -- estável mesmo com carga maior que o veículo
  local _, frente = omsi.bus.acceleration()
  local heading = omsi.bus.orientation()
  if not (frente and heading) then return end
  local dv = -efeito * frente * dt
  local h = math.rad(heading)
  pcall(omsi.bus.push, { math.sin(h) * dv, math.cos(h) * dv, 0 })
end

-- ---------------------------------------------------------------------------------------
-- Tacógrafo e fiscalização

local function tacografo_passo(dt)
  local kmh = omsi.speed()
  if kmh > 3 then
    tacografo.direcao = tacografo.direcao + dt
    tacografo.parado = 0
  else
    tacografo.parado = tacografo.parado + dt
    if tacografo.parado >= DESCANSO and tacografo.direcao > 0 then
      tacografo.direcao, tacografo.avisado = 0, false
      avisar("Descanso cumprido. O tacógrafo zerou.", "check")
    end
  end
  if tacografo.direcao > DIRECAO_MAX - 15 * 60 and not tacografo.avisado then
    tacografo.avisado = true
    avisar("Faltam 15 min para o limite de direção. Procure um lugar para descansar 30 min.", "bedtime_off", "#FB8C00", 8)
  end
  if tacografo.direcao > DIRECAO_MAX and kmh > 3 and agora - ultima_multa > 600 then
    ultima_multa = agora
    C.pagar(-cfg.multa_grave)
    carreira.multas = carreira.multas + 1
    salvar()
    avisar("Multa: direção acima de 5h30 sem descanso. -" .. C.reais(cfg.multa_grave), "warning", "#C62828", 8)
  end
end

local function fiscalizacao(dt)
  local limite = omsi.map.speed_limit()
  if not limite then excesso = 0 return end
  local kmh = omsi.speed()
  local tolerancia = (frete and frete.carga.perigosa) and 3 or 10
  if kmh > limite + tolerancia then
    excesso = excesso + dt
  else
    excesso = 0
  end
  if excesso > 3 and agora - ultima_multa > 60 then
    ultima_multa, excesso = agora, 0
    local valor = (frete and frete.carga.perigosa) and cfg.multa_grave or cfg.multa_media
    C.pagar(-valor)
    carreira.multas = carreira.multas + 1
    if frete then frete.multas = frete.multas + valor end
    salvar()
    avisar(string.format("Radar: %.0f km/h numa via de %.0f. Multa de %s", kmh, limite, C.reais(valor)), "speed", "#C62828", 7)
  end
end

-- ---------------------------------------------------------------------------------------
-- O painel

local function linha(a, b, cor)
  return { type = "row", align = "between", children = {
    { type = "text", text = a, color = "#C8C8C8" },
    { type = "text", text = b, weight = "bold", color = cor },
  } }
end

local function etiqueta(carga)
  if carga.perigosa then return "PERIGOSA", "#C62828" end
  if carga.fragil then return "FRÁGIL", "#1565C0" end
  if carga.prazo then return "URGENTE", "#6A1B9A" end
  return nil
end

local function bloco_rumo(lugar, titulo)
  local d, icone, texto = C.rumo(lugar)
  if not d then return { type = "text", text = "Entre num veículo.", color = "#C8C8C8" } end
  return { type = "row", children = {
    { type = "icon", name = icone, size = 32, color = M.cor },
    { type = "text", text = titulo .. "\n" .. lugar.nome, grow = true },
    { type = "text", text = omsi.fmt.distance(d) .. "\n" .. texto, align = "right", weight = "bold" },
  } }
end

local function painel()
  local filhos = {
    { type = "row", children = {
      { type = "icon", name = M.icone, color = M.cor },
      { type = "text", text = "RotaSim Fretes", size = 16, weight = "bold", grow = true },
      { type = "badge", text = C.reais(hoje.ganhos), color = "#2E7D32" },
    } },
  }
  local function add(e) filhos[#filhos + 1] = e end
  if estado == "livre" then
    if #quadro == 0 then
      add({ type = "text", text = "Nenhum frete por aqui ainda. Dirija um pouco: as paradas por onde você passa viram pontos de carga.", color = "#C8C8C8" })
    end
    for i, f in ipairs(quadro) do
      local tag, cor = etiqueta(f.carga)
      add({ type = "box", color = cor or M.cor, children = {
        { type = "row", children = {
          { type = "text", text = string.format("%s  ·  %.1f t", f.carga.nome, f.toneladas), weight = "bold", grow = true },
          tag and { type = "badge", text = tag, color = cor } or { type = "space", size = 0 },
        } },
        { type = "text", text = string.format("%s → %s", f.origem.nome, f.destino.nome), size = 12 },
        { type = "row", children = {
          { type = "text", text = string.format("%.1f km  ·  prazo %s", f.km, omsi.fmt.duration(f.prazo)), size = 12, color = "#C8C8C8", grow = true },
          { type = "text", text = C.reais(f.valor), weight = "bold", color = "#81C784" },
        } },
        { type = "button", id = "frete" .. i, text = "Aceitar este frete", icon = "check" },
      } })
    end
    add({ type = "button", id = "atualizar", text = "Atualizar quadro", icon = "refresh" })
  elseif frete then
    local f = frete
    local tag, cor = etiqueta(f.carga)
    add({ type = "row", children = {
      { type = "text", text = string.format("%s  ·  %.1f t", f.carga.nome, f.toneladas), weight = "bold", grow = true },
      tag and { type = "badge", text = tag, color = cor } or { type = "space", size = 0 },
    } })
    if estado == "coleta" or estado == "carregando" then
      add(bloco_rumo(f.origem, "Coleta em"))
    else
      add(bloco_rumo(f.destino, "Entrega em"))
    end
    if estado == "carregando" or estado == "descarregando" then
      local total = estado == "carregando" and f.carregar or f.carregar * 0.8
      add({ type = "text", text = estado == "carregando" and "Carregando… (freio de mão puxado)" or "Descarregando…", weight = "medium" })
      add({ type = "bar", value = relogio / total, color = M.cor })
    else
      add({ type = "text", text = "Pare na coluna e puxe o freio de mão.", color = "#C8C8C8", size = 12 })
    end
    local resta = f.prazo - f.decorrido
    add(linha("Prazo", resta >= 0 and omsi.fmt.duration(resta) or ("atrasado " .. omsi.fmt.duration(-resta)), resta < 0 and "#E57373" or nil))
    if estado == "entrega" or estado == "descarregando" then
      add(linha("Carga", string.format("%.0f%% inteira", f.integridade), f.integridade < 70 and "#E57373" or nil))
      add({ type = "bar", value = f.integridade / 100, color = f.integridade > 70 and "#43A047" or "#E53935" })
    end
    add(linha("Pagamento", C.reais(f.valor), "#81C784"))
    add({ type = "button", id = "abandonar", text = "Abandonar frete", icon = "close" })
  end
  add({ type = "divider" })
  local resta = DIRECAO_MAX - tacografo.direcao
  add(linha("Tacógrafo", string.format("%s de direção", omsi.fmt.duration(tacografo.direcao)), resta < 900 and "#E57373" or nil))
  add(linha("Carteira", C.reais(C.saldo()), "#81C784"))
  return { anchor = "right", x = 16, y = 0, width = 360, accent = M.cor, draggable = true, grab = true, children = filhos }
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
  hoje = { fretes = 0, ganhos = 0 }
  mudar("livre")
  encher_quadro()
  if #quadro == 0 then
    avisar("Ainda não conheço pontos neste mapa. Dirija um pouco e atualize o quadro.", "info")
  end
  M.mostrar()
end

function M.desativar()
  limpar_marcadores()
  frete = nil
  quadro = {}
  mudar("livre")
  ui.remove(PAINEL)
end

function M.clique(elemento)
  if not elemento then return end
  local i = elemento:match("^frete(%d+)$")
  if i then aceitar(tonumber(i))
  elseif elemento == "atualizar" then encher_quadro()
  elseif elemento == "abandonar" then abandonar()
  end
  M.mostrar()
end

function M.atalho(qual)
  if qual == "sim" and estado == "livre" then aceitar(1)
  elseif qual == "nao" and frete then abandonar() end
  M.mostrar()
end

function M.batida(kj)
  if frete and (estado == "entrega" or estado == "descarregando") then
    local perda = math.min(80, kj / 5) * (frete.carga.fragil and 2 or 1)
    frete.integridade = math.max(0, frete.integridade - perda)
    if frete.carga.perigosa and kj > 50 then
      avisar("Vazamento! Carga perigosa danificada.", "warning", "#C62828", 8)
    else
      avisar(string.format("A carga sofreu com a batida: -%.0f%%", perda), "warning", "#C62828")
    end
  end
end

local acumulado = 0
function M.quadro(dt)
  agora = agora + dt
  relogio = relogio + dt
  quadro_idade = quadro_idade + dt
  tacografo_passo(dt)
  fiscalizacao(dt)
  local f = frete
  if f then f.decorrido = f.decorrido + dt end
  if estado == "livre" then
    if quadro_idade > 300 then encher_quadro() end
  elseif estado == "coleta" then
    if C.parado_em(f.origem, RAIO, false) and omsi.bus.handbrake() ~= false then
      mudar("carregando")
    end
  elseif estado == "carregando" then
    if not C.parado_em(f.origem, RAIO, false) or omsi.bus.handbrake() == false then
      mudar("coleta")
    elseif relogio >= f.carregar then
      C.desmarcar("frete_coleta")
      C.marcar("frete_entrega", f.destino, ROXO)
      mudar("entrega")
      avisar(string.format("Carregado. Entrega em %s, prazo %s", f.destino.nome, omsi.fmt.duration(f.prazo - f.decorrido)), "route")
    end
  elseif estado == "entrega" then
    f.km_rodado = f.km_rodado + omsi.speed() / 3.6 * dt
    if f.carga.fragil then
      local lado, frente = omsi.bus.acceleration()
      local tranco = math.max(math.abs(lado or 0), math.abs(frente or 0))
      if tranco > 3 then f.integridade = math.max(0, f.integridade - (tranco - 3) * 2 * dt) end
    end
    if f.carga.prazo and f.decorrido > f.prazo then
      f.integridade = math.max(0, f.integridade - dt / 60) -- a fruta passa do ponto
    end
    if C.parado_em(f.destino, RAIO, false) and omsi.bus.handbrake() ~= false then
      mudar("descarregando")
    end
  elseif estado == "descarregando" then
    if not C.parado_em(f.destino, RAIO, false) or omsi.bus.handbrake() == false then
      mudar("entrega")
    elseif relogio >= f.carregar * 0.8 then
      entregar()
    end
  end
  acumulado = acumulado + dt
  if acumulado >= 0.4 then
    acumulado = 0
    M.mostrar()
  end
end

--- Cada quadro, também fora dos meio segundos: o peso precisa de todos.
function M.fisica(dt)
  peso_da_carga(dt)
end

function M.resumo()
  return string.format("%d fretes · %.0f t · %s", carreira.fretes, carreira.toneladas, C.reais(carreira.ganhos))
end

function M.estado()
  return estado
end

return M
