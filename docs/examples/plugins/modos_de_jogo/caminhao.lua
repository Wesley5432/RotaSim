-- plugins/modos_de_jogo/caminhao.lua: o modo Caminhoneiro.
--
-- Escolha um frete no quadro: a carga, o peso, de onde a onde, o pagamento e o prazo.
-- Vá até a coluna laranja, pare e puxe o freio de mão para carregar; leve a carga até a
-- coluna roxa e descarregue do mesmo jeito. Com a carga, o veículo fica mais pesado:
-- arranca e freia mais devagar. Carga frágil sofre com trancos, carga perigosa não pode
-- correr, batidas estragam qualquer carga, e a fiscalização multa quem passa do limite.
-- O tacógrafo conta as horas ao volante: depois de 5h30 seguidas é preciso parar 30 min.
--
-- A carreira tem níveis: cada entrega dá experiência, e cada nível paga um pouco mais e
-- libera cargas mais pesadas, as frágeis (nível 2) e as perigosas (nível 3, o curso MOPP).
-- O quadro mostra o lucro estimado (o pagamento menos o diesel e o desgaste da viagem com a
-- carga). Carregado, o caminhão gasta mais diesel; curva forte faz a carga correr na
-- carroceria; com 10 t ou mais o limite é de 80 km/h mesmo numa via mais rápida.
--
-- No multiplayer, "Convidar para comboio" manda o seu frete aos outros caminhoneiros da
-- sessão: quem aceitar leva a mesma carga ao mesmo destino, e se vocês entregarem com até
-- 3 minutos de diferença, cada um ganha 15 % a mais.

local C = require("comum")
local E = require("economia")
local R = require("rede")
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
carreira.xp = carreira.xp or 0
local hoje = { fretes = 0, ganhos = 0 }

local estado = "livre" -- livre, coleta, carregando, entrega, descarregando
local quadro = {}      -- as ofertas do quadro de fretes
local quadro_idade = math.huge
local frete = nil
local relogio = 0
local tacografo = { direcao = 0, parado = 0, avisado = false }
local ultima_multa_radar = -math.huge
local ultima_multa_tacografo = -math.huge
local excesso = 0
local agora = 0 -- segundos de jogo desde que o modo começou
local convites = {} -- fretes que outros caminhoneiros mandaram para comboio
-- jid -> { parceiros = {id = true}, minha = momento, outra = momento, bonus = já pago }; os
-- momentos são omsi.time(), que anda também com o jogador em outro modo
local entregas = {}
local ligado = false -- o modo está rodando (as mensagens da rede chegam sempre)
local JANELA_COMBOIO = 180
local BONUS_COMBOIO = 0.15
local LIMITE_CARREGADO = 80 -- km/h, com 10 t ou mais
local ultima_amarracao = -math.huge

-- Os níveis da carreira: a experiência a partir da qual valem e o nome.
local NIVEIS = {
  { 0, "Iniciante" }, { 300, "Motorista" }, { 900, "Experiente" },
  { 2000, "Veterano" }, { 4000, "Mestre da estrada" }, { 7000, "Lenda do asfalto" },
}

--- O nível (1..6) de `xp`, o nome dele e quanto falta para o próximo (nil no último).
local function nivel(xp)
  local n = 1
  for i, v in ipairs(NIVEIS) do
    if xp >= v[1] then n = i end
  end
  local proximo = NIVEIS[n + 1]
  return n, NIVEIS[n][2], proximo and proximo[1] or nil, NIVEIS[n][1]
end

--- O que o nível de agora libera: a carga que pode levar.
local function pode_levar(carga, n)
  if carga.perigosa and n < 3 then return false end
  if carga.fragil and n < 2 then return false end
  return true
end

--- As toneladas que o nível deixa levar (11 t no 1, até 26 t).
local function peso_maximo(n)
  return 8 + n * 3
end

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

local function valor_do_frete(carga, toneladas, km)
  local n = nivel(carreira.xp)
  return (cfg.frete_base + km * cfg.frete_por_km * (1 + toneladas / 12)) * carga.taxa * (1 + (n - 1) * 0.04)
end

--- O pagamento menos o diesel e o desgaste da viagem (a ida até a coleta vazio e a entrega
--- com a carga); nil com a economia desligada.
local function lucro_estimado(f)
  if not E.ligada() then return nil end
  local ate = f.ate_coleta or 0
  return f.valor - E.custo_estimado(ate, 0) - E.custo_estimado(f.km, f.toneladas)
end

--- O registro do comboio `jid` (criado vazio na primeira vez).
local function comboio(jid)
  local e = entregas[jid]
  if not e then
    e = { parceiros = {} }
    entregas[jid] = e
  end
  return e
end

local function gerar_frete()
  local x, y = omsi.position()
  if not x then return nil end
  local n = nivel(carreira.xp)
  local possiveis = {}
  for i, c in ipairs(CARGAS) do
    if pode_levar(c, n) then possiveis[#possiveis + 1] = i end
  end
  local carga_i = possiveis[omsi.util.random(1, #possiveis)]
  local carga = CARGAS[carga_i]
  local origem = C.escolher_lugar(x, y, 100, 2500, nil, 40)
  if not origem then return nil end
  local destino = C.escolher_lugar(origem.x, origem.y, 1500, 8000, origem, 200)
  if not destino then return nil end
  local maximo = math.max(carga.peso[1], math.min(carga.peso[2], peso_maximo(n)))
  local toneladas = omsi.util.random(carga.peso[1] * 10, maximo * 10) / 10
  local km = C.dist(destino, origem.x, origem.y) * 1.35 / 1000
  local valor = valor_do_frete(carga, toneladas, km)
  local carregar = 20 + toneladas * 4
  -- o prazo: a viagem a 35 km/h, com folga, mais carga e descarga e a ida até a coleta
  local ate_coleta = C.dist(origem, x, y) * 1.35 / 1000
  local prazo = ((km + ate_coleta) / 35 * 3600 * 1.6 + carregar * 2 + 600) * (carga.prazo or 1)
  return {
    carga = carga, carga_i = carga_i, toneladas = toneladas, origem = origem, destino = destino, km = km,
    valor = valor, prazo = prazo, carregar = carregar, ate_coleta = ate_coleta,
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
    E.multa(multa, "Frete abandonado")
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
  if f.jid then
    local e = comboio(f.jid)
    local t = omsi.time()
    e.minha, e.valor = t, valor
    R.enviar(0, "en", f.jid)
    if e.outra and t - e.outra <= JANELA_COMBOIO and not e.bonus then
      e.bonus = true
      valor = valor * (1 + BONUS_COMBOIO)
      notas[#notas + 1] = "comboio completo (+15%)"
    end
  end
  E.lancar("fretes", valor, f.carga.nome .. " entregue")
  -- a experiência: os km, as toneladas, e mais pela entrega no prazo e com a carga inteira
  local nivel_antes = nivel(carreira.xp)
  -- (a distância do XP é a que este jogo rodou, no máximo a do frete: num comboio, o
  -- trajeto vem de outro jogador e não pode dar carreira sem estrada)
  local km_xp = math.min(f.km, f.km_rodado / 1000)
  local xp = math.floor(km_xp * 12 + f.toneladas * 4 + (atraso <= 0 and 30 or 0) + f.integridade / 5)
  carreira.xp = carreira.xp + xp
  local nivel_agora, nome_nivel = nivel(carreira.xp)
  notas[#notas + 1] = string.format("+%d XP", xp)
  carreira.fretes = carreira.fretes + 1
  carreira.ganhos = carreira.ganhos + valor
  carreira.km = carreira.km + f.km_rodado / 1000
  carreira.toneladas = carreira.toneladas + f.toneladas
  hoje.fretes, hoje.ganhos = hoje.fretes + 1, hoje.ganhos + valor
  salvar()
  local texto = string.format("%s entregue em %s: +%s", f.carga.nome, f.destino.nome, C.reais(valor))
  if #notas > 0 then texto = texto .. "\n" .. table.concat(notas, ", ") end
  avisar(texto, "emoji_events", "#2E7D32", 8)
  if nivel_agora > nivel_antes then
    local libera = nivel_agora == 2 and " Agora você leva cargas frágeis."
      or nivel_agora == 3 and " Curso MOPP concluído: cargas perigosas liberadas."
      or string.format(" Fretes de até %d t e pagamento maior.", peso_maximo(nivel_agora))
    avisar(string.format("Nível %d: %s!%s", nivel_agora, nome_nivel, libera), "military_tech", "#F9A825", 8)
  end
  R.chat(string.format("[Fretes] %s entregue em %s: %s", f.carga.nome, f.destino.nome, C.reais(valor)))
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
  if tacografo.direcao > DIRECAO_MAX and kmh > 3 and agora - ultima_multa_tacografo > 600 then
    ultima_multa_tacografo = agora
    E.multa(cfg.multa_grave, "Tacógrafo: sem descanso")
    carreira.multas = carreira.multas + 1
    salvar()
    avisar("Multa: direção acima de 5h30 sem descanso. -" .. C.reais(cfg.multa_grave), "warning", "#C62828", 8)
  end
end

local function fiscalizacao(dt)
  local limite = omsi.map.speed_limit()
  if not limite then excesso = 0 return end
  local carregado = frete and frete.toneladas >= 10 and (estado == "entrega" or estado == "descarregando")
  if carregado and limite > LIMITE_CARREGADO then limite = LIMITE_CARREGADO end
  local kmh = omsi.speed()
  local tolerancia = (frete and frete.carga.perigosa) and 3 or 10
  if kmh > limite + tolerancia then
    excesso = excesso + dt
  else
    excesso = 0
  end
  if excesso > 3 and agora - ultima_multa_radar > 60 then
    ultima_multa_radar, excesso = agora, 0
    local valor = (frete and frete.carga.perigosa) and cfg.multa_grave or cfg.multa_media
    E.multa(valor, "Radar")
    carreira.multas = carreira.multas + 1
    if frete then frete.multas = frete.multas + valor end
    salvar()
    avisar(string.format("Radar: %.0f km/h numa via de %.0f. Multa de %s", kmh, limite, C.reais(valor)), "speed", "#C62828", 7)
  end
end

-- ---------------------------------------------------------------------------------------
-- Comboio (multiplayer)

local function convidar()
  local f = frete
  if not (f and R.ativo()) then return end
  local resta = f.prazo - f.decorrido
  if resta < 60 then
    -- (quem recebe só aceita convites com pelo menos 1 minuto de prazo)
    avisar("Prazo curto demais para comboio.", "schedule", "#757575")
    return
  end
  f.jid = f.jid or R.novo_id()
  local e = comboio(f.jid)
  e.convidados = e.convidados or {}
  local enviados = 0
  for _, j in ipairs(R.ranking()) do
    if j.modo == "caminhao" then
      e.convidados[j.id] = true
      R.enviar(j.id, "cv", f.jid, f.carga_i, f.toneladas * 10, f.origem.x, f.origem.y, f.origem.z or 0,
        f.destino.x, f.destino.y, f.destino.z or 0, f.valor, resta, f.carregar)
      enviados = enviados + 1
    end
  end
  if enviados == 0 then
    avisar("Nenhum outro caminhoneiro na sessão agora.", "info", "#757575")
  else
    f.convidou = true
    avisar(string.format("Convite de comboio enviado a %d caminhoneiro(s).", enviados), "group")
  end
end

local function lugar_da_rede(x, y, z, padrao)
  local perto, d = nil, 60
  for _, l in ipairs(C.lugares()) do
    local e = C.dist(l, x, y)
    if e < d then perto, d = l, e end
  end
  return perto or { nome = padrao, x = x, y = y, z = z }
end

R.on("cv", function(de, c)
  -- (cada campo na sua faixa; o pagamento é calculado aqui, não o que veio na mensagem)
  local n = R.nums(c, {
    R.ID, { 1, #CARGAS, true }, { 1, 400, true },   -- toneladas × 10: até 40 t
    R.COORD, R.COORD, R.COORD, R.COORD, R.COORD, R.COORD,
    { 0, 10000000 },                                -- o valor de quem convida (não usado)
    { 60, 86400 },                                  -- o prazo que resta, segundos
    { 1, 1000 },                                    -- segundos de carga
  })
  if not ligado or not n or R.dono(n[1]) ~= de then return end
  for _, v in ipairs(convites) do if v.jid == n[1] then return end end
  if frete and frete.jid == n[1] then return end
  local origem = lugar_da_rede(n[4], n[5], n[6], "Coleta")
  local destino = lugar_da_rede(n[7], n[8], n[9], "Entrega")
  local carga, toneladas = CARGAS[n[2]], n[3] / 10
  local km = C.dist(destino, origem.x, origem.y) * 1.35 / 1000
  local f = {
    jid = n[1], de = de, carga = carga, carga_i = n[2], toneladas = toneladas,
    origem = origem, destino = destino, km = km,
    valor = valor_do_frete(carga, toneladas, km), prazo = n[11], carregar = 20 + toneladas * 4,
    integridade = 100, multas = 0, km_rodado = 0, decorrido = 0,
  }
  -- (quem convidou já é parceiro: a entrega dele conta mesmo antes de este jogo aceitar)
  comboio(f.jid).parceiros[de] = true
  table.insert(convites, 1, f)
  if #convites > 3 then table.remove(convites) end
  avisar(string.format("%s chama para comboio: %s até %s", R.nome(de), f.carga.nome, destino.nome), "group")
  M.mostrar()
end)

--- Uma entrega de comboio: só conta a de um parceiro deste comboio, e só a primeira de cada (o
--- aviso é a palavra do parceiro: numa sessão de LAN não há como conferir a entrega dele).
R.on("en", function(de, c)
  local jid = R.num(c, 1, R.ID[1], R.ID[2], true)
  local e = jid and entregas[jid]
  -- a entrega de cada parceiro vale uma vez: repetir o aviso não renova o horário
  if not (e and e.parceiros[de]) then return end
  e.entregaram = e.entregaram or {}
  if e.entregaram[de] then return end
  local t = omsi.time()
  e.entregaram[de] = t
  e.outra = t
  -- quem entregou antes ganha o bônus quando o parceiro chega a tempo
  if e.minha and t - e.minha <= JANELA_COMBOIO and not e.bonus then
    e.bonus = true
    local extra = (e.valor or 0) * BONUS_COMBOIO
    E.lancar("bonus", extra, "Bônus de comboio")
    carreira.ganhos = carreira.ganhos + extra
    hoje.ganhos = hoje.ganhos + extra
    salvar()
    avisar("Comboio completo! Bônus de " .. C.reais(extra), "group", "#2E7D32", 7)
  end
end)

--- Por que a carreira deste jogo não deixa levar o frete `f` (nil: deixa).
local function impedimento(f)
  local n = nivel(carreira.xp)
  if not pode_levar(f.carga, n) then
    return f.carga.perigosa and "Carga perigosa: libera no nível 3." or "Carga frágil: libera no nível 2."
  end
  if f.toneladas > peso_maximo(n) then
    return string.format("%.1f t: seu nível leva até %d t.", f.toneladas, peso_maximo(n))
  end
end

local function aceitar_convite(i)
  local f = convites[i]
  if not f or estado ~= "livre" then return end
  -- (o convite vem de outro jogo: a carreira de quem aceita é que decide)
  local motivo = impedimento(f)
  if motivo then
    avisar(motivo, "lock", "#757575")
    return
  end
  table.remove(convites, i)
  frete = f
  mudar("coleta")
  C.marcar("frete_coleta", f.origem, LARANJA)
  comboio(f.jid).parceiros[f.de] = true
  R.enviar(f.de, "cj", f.jid)
  avisar(string.format("Comboio com %s: %.1f t de %s. Coleta em %s", R.nome(f.de), f.toneladas, f.carga.nome, f.origem.nome), "group")
end

--- Alguém entrou num comboio deste jogo: vale só de quem foi convidado, também depois que
--- este jogo já entregou (o registro do comboio fica).
R.on("cj", function(de, c)
  local jid = R.num(c, 1, R.ID[1], R.ID[2], true)
  local e = jid and R.dono(jid) == R.eu() and entregas[jid]
  if e and e.convidados and e.convidados[de] then
    e.parceiros[de] = true
    avisar(R.nome(de) .. " entrou no seu comboio.", "group", "#2E7D32")
  end
end)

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
    local n, nome_nivel, proximo, base = nivel(carreira.xp)
    add(linha("Nível " .. n, nome_nivel, "#FFD54F"))
    if proximo then
      add({ type = "bar", id = "xp", value = (carreira.xp - base) / (proximo - base), color = "#FFD54F" })
      add({ type = "text", text = string.format("%d / %d XP  ·  até %d t%s", carreira.xp, proximo, peso_maximo(n),
        n < 3 and "  ·  perigosas no nível 3" or ""), size = 11, color = "#9E9E9E" })
    end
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
        lucro_estimado(f) and { type = "text", text = "Lucro estimado (menos diesel e desgaste): " .. C.reais(lucro_estimado(f)), size = 12, color = lucro_estimado(f) >= 0 and "#A5D6A7" or "#E57373" } or { type = "space", size = 0 },
        { type = "button", id = "frete" .. i, text = "Aceitar este frete", icon = "check" },
      } })
    end
    for i, f in ipairs(convites) do
      add({ type = "box", color = "#00897B", children = {
        { type = "text", text = string.format("Comboio de %s", R.nome(f.de)), weight = "bold" },
        { type = "text", text = string.format("%s  ·  %.1f t  ·  %s → %s", f.carga.nome, f.toneladas, f.origem.nome, f.destino.nome), size = 12 },
        { type = "row", children = {
          { type = "text", text = "prazo " .. omsi.fmt.duration(f.prazo), size = 12, color = "#C8C8C8", grow = true },
          { type = "text", text = C.reais(f.valor), weight = "bold", color = "#81C784" },
        } },
        impedimento(f) and { type = "text", text = impedimento(f), size = 12, color = "#E57373" }
          or { type = "button", id = "conv" .. i, text = "Entrar no comboio", icon = "group" },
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
    if R.ativo() and not f.de and not f.convidou then
      add({ type = "button", id = "convidar", text = "Convidar para comboio", icon = "group" })
    elseif f.jid then
      add({ type = "text", text = "Comboio: entreguem com até 3 min de diferença para +15 %.", size = 12, color = "#80CBC4" })
    end
    add({ type = "button", id = "abandonar", text = "Abandonar frete", icon = "close" })
  end
  add({ type = "divider" })
  local resta = DIRECAO_MAX - tacografo.direcao
  add(linha("Tacógrafo", string.format("%s de direção", omsi.fmt.duration(tacografo.direcao)), resta < 900 and "#E57373" or nil))
  if E.ligada() then
    add(linha("Despesas hoje", C.reais(-E.despesas()), "#E57373"))
    add(linha("Resultado de hoje", C.reais(E.liquido()), E.liquido() >= 0 and "#81C784" or "#E57373"))
  end
  add(linha("Carteira", C.reais(C.saldo()), C.saldo() >= 0 and "#81C784" or "#E57373"))
  return { anchor = "right", x = 16, y = 0, width = 360, accent = M.cor, draggable = true, grab = true, children = filhos }
end

function M.mostrar()
  if ligado then ui.set(PAINEL, painel()) end
end

--- As colunas de luz do alvo de agora, depois de ligar ou desligar os marcadores.
function M.remarcar()
  limpar_marcadores()
  if not (ligado and frete) then return end
  if estado == "coleta" or estado == "carregando" then
    C.marcar("frete_coleta", frete.origem, LARANJA)
  elseif estado == "entrega" or estado == "descarregando" then
    C.marcar("frete_entrega", frete.destino, ROXO)
  end
end

-- ---------------------------------------------------------------------------------------
-- O modo

function M.configurar(c)
  cfg = c
end

function M.ativar()
  ligado = true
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
  convites = {}
  quadro = {}
  mudar("livre")
  ligado = false
  ui.remove(PAINEL)
end

function M.clique(elemento)
  if not elemento then return end
  local i = elemento:match("^frete(%d+)$")
  local cv = elemento:match("^conv(%d+)$")
  if i then aceitar(tonumber(i))
  elseif cv then aceitar_convite(tonumber(cv))
  elseif elemento == "convidar" then convidar()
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
    local lado, frente = omsi.bus.acceleration()
    if f.carga.fragil then
      local tranco = math.max(math.abs(lado or 0), math.abs(frente or 0))
      if tranco > 3 then f.integridade = math.max(0, f.integridade - (tranco - 3) * 2 * dt) end
    elseif math.abs(lado or 0) > 4 then
      -- curva forte: a carga corre na carroceria (a frágil já sofre com qualquer tranco)
      f.integridade = math.max(0, f.integridade - (math.abs(lado) - 4) * dt)
      if agora - ultima_amarracao > 20 then
        ultima_amarracao = agora
        avisar("Curva forte: a carga correu na carroceria.", "warning", "#FB8C00")
      end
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

--- O consumo e o desgaste a mais com a carga (1 sem carga).
function M.fator_consumo()
  if not (frete and (estado == "entrega" or estado == "descarregando")) then return 1 end
  local massa = (omsi.bus.mass() or 12000) / 1000
  return 1 + frete.toneladas / massa * 0.6
end

--- Cada quadro, também fora dos meio segundos: o peso precisa de todos.
function M.fisica(dt)
  peso_da_carga(dt)
end

--- Para o celular: o app (nome, ganhos de hoje, a situação em uma linha) e, quando há, o
--- lugar aonde ir agora.
function M.app()
  local f, alvo, linha = frete, nil, nil
  if estado == "livre" then
    linha = #quadro > 0 and string.format("%d fretes no quadro. Escolha um no painel.", #quadro)
      or "Nenhum frete ainda: dirija um pouco."
  elseif f and (estado == "coleta" or estado == "carregando") then
    linha = estado == "carregando" and "Carregando… (freio de mão puxado)" or "Pare na coluna laranja e puxe o freio de mão."
    alvo = { lugar = f.origem, titulo = "Coleta: " .. f.carga.nome, cor = "#F57C00" }
  elseif f then
    local resta = f.prazo - f.decorrido
    linha = estado == "descarregando" and "Descarregando…"
      or string.format("Prazo %s  ·  carga %.0f%%", resta >= 0 and omsi.fmt.duration(resta) or ("atrasado " .. omsi.fmt.duration(-resta)), f.integridade)
    alvo = { lugar = f.destino, titulo = "Entrega: " .. f.carga.nome, cor = "#A64DFF" }
  end
  return { nome = "RotaSim Fretes", icone = M.icone, cor = M.cor, ganhos = E.ligada() and E.liquido() or hoje.ganhos, linha = linha or "", alvo = alvo }
end

function M.resumo()
  local n, nome_nivel = nivel(carreira.xp)
  return string.format("Nível %d (%s) · %d fretes · %.0f t · %s", n, nome_nivel, carreira.fretes, carreira.toneladas, C.reais(carreira.ganhos))
end

function M.estado()
  return estado
end

function M.carreira()
  return carreira
end

return M
