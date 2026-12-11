-- plugins/modos_de_jogo/comum.lua: o que os modos dividem.
--
--   lugares   os pontos do mapa conhecidos (paradas e pontos de início), guardados por mapa
--             conforme o jogador dirige: os tiles longe da câmera não estão carregados
--   marcador  uma coluna de luz no mundo, para achar o ponto de embarque ou de entrega
--   carteira  o dinheiro do jogador, o mesmo nos dois modos
--   direção   para onde virar, em texto e ícone, e a que distância

local C = {}

-- ---------------------------------------------------------------------------------------
-- Dinheiro

--- "R$ 1.234,50" (o jeito brasileiro, que omsi.fmt.money não faz).
function C.reais(v)
  v = tonumber(v) or 0
  local neg = v < 0
  local centavos = math.floor(math.abs(v) * 100 + 0.5)
  local inteiro = tostring(centavos // 100)
  local milhar = inteiro:reverse():gsub("(%d%d%d)", "%1."):reverse():gsub("^%.", "")
  return string.format("%sR$ %s,%02d", neg and "-" or "", milhar, centavos % 100)
end

local carteira = omsi.storage.get("carteira") or { saldo = 0 }
local economia = omsi.storage.get("economia") or {
  receita = 0, despesas = 0, experiencia = 0, reputacao = 50, historico = {},
}
economia.receita = tonumber(economia.receita) or 0
economia.despesas = tonumber(economia.despesas) or 0
economia.experiencia = tonumber(economia.experiencia) or 0
economia.reputacao = tonumber(economia.reputacao) or 50
economia.historico = type(economia.historico) == "table" and economia.historico or {}

local function salvar_economia()
  omsi.storage.set("economia", economia)
end

function C.saldo()
  return tonumber(carteira.saldo) or 0
end

--- Põe (ou tira, com valor negativo) dinheiro na carteira e registra o movimento.
function C.pagar(valor, categoria)
  valor = tonumber(valor)
  if not valor or valor ~= valor or valor == math.huge or valor == -math.huge then return false end
  carteira.saldo = C.saldo() + valor
  if valor >= 0 then economia.receita = economia.receita + valor
  else economia.despesas = economia.despesas + math.abs(valor) end
  table.insert(economia.historico, 1, {
    valor = valor, categoria = tostring(categoria or (valor >= 0 and "Receita" or "Despesa")),
    saldo = carteira.saldo, hora = omsi.time() or 0,
  })
  while #economia.historico > 40 do table.remove(economia.historico) end
  omsi.storage.set("carteira", carteira)
  salvar_economia()
  return true
end

--- Recompensa de carreira compartilhada entre motorista de app e caminhoneiro.
function C.registrar_xp(pontos, atividade, reputacao)
  pontos = math.max(0, math.floor(tonumber(pontos) or 0))
  reputacao = tonumber(reputacao) or 0
  economia.experiencia = economia.experiencia + pontos
  economia.reputacao = math.max(0, math.min(100, economia.reputacao + reputacao))
  economia.ultima_atividade = tostring(atividade or "Transporte")
  salvar_economia()
end

--- Perfil e progressão: cada nível exige mais experiência, sem resetar a carteira.
function C.perfil()
  local nivel = math.floor(math.sqrt(economia.experiencia / 500)) + 1
  local inicio = (nivel - 1) * (nivel - 1) * 500
  local proximo = nivel * nivel * 500
  return {
    nivel = nivel, experiencia = economia.experiencia,
    progresso = math.max(0, economia.experiencia - inicio),
    necessario = math.max(1, proximo - inicio),
    reputacao = economia.reputacao, receita = economia.receita, despesas = economia.despesas,
    lucro = economia.receita - economia.despesas,
    ultima_atividade = economia.ultima_atividade or "Nenhuma",
  }
end

function C.extrato(limite)
  local out = {}
  for i, item in ipairs(economia.historico) do
    if i > (limite or 8) then break end
    out[#out + 1] = item
  end
  return out
end

-- ---------------------------------------------------------------------------------------
-- Lugares do mapa

local chave, lugares = nil, {}
local MAX_LUGARES = 400

--- Os lugares guardados do mapa aberto (o mapa pode mudar sem o plugin recarregar).
local function do_mapa()
  local k = "lugares:" .. (omsi.map.name() or "mapa")
  if k ~= chave then
    chave = k
    lugares = omsi.storage.get(chave) or {}
  end
end

local function ja_tem(nome, x, y)
  for _, l in ipairs(lugares) do
    if l.nome == nome and math.abs(l.x - x) < 40 and math.abs(l.y - y) < 40 then
      return true
    end
  end
  return false
end

--- Junta aos lugares conhecidos as paradas e os pontos de início dos tiles carregados.
function C.coletar_lugares()
  do_mapa()
  local novos = 0
  local function junta(nome, x, y, z, heading)
    if not (x and y) or nome == nil or nome == "" then return end
    if ja_tem(nome, x, y) then return end
    if #lugares >= MAX_LUGARES then table.remove(lugares, 1) end
    lugares[#lugares + 1] = { nome = nome, x = x, y = y, z = z or 0, heading = heading or 0 }
    novos = novos + 1
  end
  for _, s in ipairs(omsi.map.stops() or {}) do
    junta(s.name, s.x, s.y, s.z, s.heading)
  end
  for _, e in ipairs(omsi.map.entrypoints() or {}) do
    junta(e.name, e.x, e.y, e.z, e.heading)
  end
  if novos > 0 then omsi.storage.set(chave, lugares) end
  return #lugares
end

function C.lugares()
  do_mapa()
  return lugares
end

local function dist(a, x, y)
  local dx, dy = a.x - x, a.y - y
  return math.sqrt(dx * dx + dy * dy)
end
C.dist = dist

--- Um lugar a uma distância entre `min` e `max` metros de (x, y), ao acaso; sem nenhum
--- nessa faixa, o mais perto de `max` que esteja a mais de `longe_de` metros. `fora` é um
--- lugar a não repetir.
function C.escolher_lugar(x, y, min, max, fora, longe_de)
  do_mapa()
  local faixa, todos = {}, {}
  for _, l in ipairs(lugares) do
    if l ~= fora then
      local d = dist(l, x, y)
      if d >= (longe_de or 0) then
        todos[#todos + 1] = { l = l, d = d }
        if d >= min and d <= max then faixa[#faixa + 1] = l end
      end
    end
  end
  if #faixa > 0 then
    return faixa[omsi.util.random(1, #faixa)]
  end
  local melhor, erro = nil, math.huge
  for _, t in ipairs(todos) do
    local e = t.d < min and (min - t.d) or (t.d > max and (t.d - max) or 0)
    if e < erro then melhor, erro = t.l, e end
  end
  return melhor
end

-- ---------------------------------------------------------------------------------------
-- Marcadores no mundo

local tem_mesh = omsi.game.has == nil or omsi.game.has("mesh.set")
local tem_luz = omsi.game.has == nil or omsi.game.has("light.set")
C.marcadores_ligados = true

--- Uma coluna de luz de `altura` metros em (x, y, z), na cor {r, g, b}.
function C.marcar(id, lugar, cor, altura)
  if not (C.marcadores_ligados and lugar) then return end
  altura = altura or 30
  local r = 0.8
  if tem_mesh then
    local p = {
      -r, -r, 0, r, -r, 0, r, r, 0, -r, r, 0,
      -r, -r, altura, r, -r, altura, r, r, altura, -r, r, altura,
    }
    local i = { 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7, 4, 5, 6, 4, 6, 7 }
    pcall(omsi.mesh.set, id, {
      positions = p, indices = i, origin = { lugar.x, lugar.y, lugar.z or 0 },
      color = { cor[1], cor[2], cor[3], 0.45 }, two_sided = true,
    })
  end
  if tem_luz then
    pcall(omsi.light.set, id, {
      x = lugar.x, y = lugar.y, z = (lugar.z or 0) + 4, radius = 25, intensity = 3,
      color = { cor[1], cor[2], cor[3] },
    })
  end
end

function C.desmarcar(id)
  if tem_mesh then pcall(omsi.mesh.remove, id) end
  if tem_luz then pcall(omsi.light.remove, id) end
end

-- ---------------------------------------------------------------------------------------
-- Direção

--- Para onde fica o lugar visto do ônibus: metros, ícone de seta e um texto curto.
function C.rumo(lugar)
  local x, y, _, heading = omsi.position()
  if not (x and lugar) then return nil end
  local direita, frente = omsi.vec.to_local(lugar.x, lugar.y, x, y, heading)
  local d = math.sqrt(direita * direita + frente * frente)
  local ang = math.deg(math.atan(direita, frente)) -- 0 à frente, + à direita
  local icone, texto
  local a = math.abs(ang)
  if d < 25 then
    icone, texto = "location_on", "Você chegou"
  elseif a < 20 then
    icone, texto = "straight", "Em frente"
  elseif a < 60 then
    icone, texto = ang > 0 and "turn_slight_right" or "turn_slight_left", ang > 0 and "Levemente à direita" or "Levemente à esquerda"
  elseif a < 140 then
    icone, texto = ang > 0 and "turn_right" or "turn_left", ang > 0 and "À direita" or "À esquerda"
  else
    icone, texto = "u_turn_left", "Faça o retorno"
  end
  return d, icone, texto
end

--- "Parado no lugar": perto, sem andar, e (num ônibus com portas) com uma porta aberta.
function C.parado_em(lugar, raio, precisa_porta)
  if not lugar then return false end
  local x, y = omsi.position()
  if not x then return false end
  if dist(lugar, x, y) > raio then return false end
  if omsi.speed() > 2 then return false end
  if precisa_porta and (omsi.bus.door_count() or 0) > 0 then
    return omsi.bus.doors_open() == true
  end
  return true
end

-- ---------------------------------------------------------------------------------------
-- Tempo do jogo

function C.hora()
  local t = omsi.world.time() or 43200
  return t / 3600
end

function C.estrelas(n)
  n = math.max(0, math.min(5, math.floor(n + 0.5)))
  return string.rep("★", n) .. string.rep("☆", 5 - n)
end

return C
