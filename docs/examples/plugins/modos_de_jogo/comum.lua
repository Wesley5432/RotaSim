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

function C.saldo()
  return carteira.saldo
end

--- Põe (ou tira, com valor negativo) dinheiro da carteira e guarda.
function C.pagar(valor)
  carteira.saldo = carteira.saldo + valor
  omsi.storage.set("carteira", carteira)
end

-- ---------------------------------------------------------------------------------------
-- Lugares do mapa

local chave, lugares = nil, {}
local MAX_LUGARES = 400

--- O nome de um lugar como se lê: o código colado na frente de uma parada vai para o fim
--- ("120Terminal Senador Canedo" vira "Terminal Senador Canedo (120)").
function C.nome_lugar(nome)
  if type(nome) ~= "string" then return nome end
  local codigo, resto = nome:match("^(%d+)(.*)$")
  if not codigo then return nome end
  resto = resto:match("^%s*(.-)$")
  -- (o separador inteiro: "–" e "·" têm mais de um byte em UTF-8)
  for _, sep in ipairs({ "-", "–", "·" }) do
    if resto:sub(1, #sep) == sep then
      resto = resto:sub(#sep + 1):match("^%s*(.-)$")
      break
    end
  end
  if resto == "" or resto:match("^%d") then return nome end
  return resto .. " (" .. codigo .. ")"
end

--- Os lugares guardados do mapa aberto (o mapa pode mudar sem o plugin recarregar).
local function do_mapa()
  local k = "lugares:" .. (omsi.map.name() or "mapa")
  if k ~= chave then
    chave = k
    lugares = omsi.storage.get(chave) or {}
    for _, l in ipairs(lugares) do l.nome = C.nome_lugar(l.nome) end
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
    nome = C.nome_lugar(nome)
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
  -- (fina e clara: a câmera de fora que passa por ela não fica toda colorida)
  local r = 0.3
  if tem_mesh then
    local p = {
      -r, -r, 0, r, -r, 0, r, r, 0, -r, r, 0,
      -r, -r, altura, r, -r, altura, r, r, altura, -r, r, altura,
    }
    local i = { 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7, 4, 5, 6, 4, 6, 7 }
    pcall(omsi.mesh.set, id, {
      positions = p, indices = i, origin = { lugar.x, lugar.y, lugar.z or 0 },
      color = { cor[1], cor[2], cor[3], 0.3 }, two_sided = true,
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

local tem_navegacao = omsi.map and type(omsi.map.navigation) == "function"

--- A rota do navegador até o lugar, quando ele leva até lá: os metros pelas ruas (nil
--- enquanto calcula) e a situação (navigating, rerouting, unreachable, pending, arrived).
function C.pela_rota(lugar)
  if not (tem_navegacao and lugar) then return nil end
  local ok, n = pcall(omsi.map.navigation)
  if not (ok and n and n.x and n.y) then return nil end
  if math.abs(n.x - lugar.x) >= 1 or math.abs(n.y - lugar.y) >= 1 then return nil end
  return n.distance, n.status
end

--- Para onde fica o lugar visto do ônibus: metros, ícone de seta, um texto curto e se os
--- metros são os da rota pelas ruas. Com uma rota no navegador, a seta em linha reta
--- desmentiria o caminho (um "faça o retorno" com a rota seguindo em frente): o texto manda
--- seguir a rota, e a distância é a dela.
function C.rumo(lugar)
  local x, y, _, heading = omsi.position()
  if not (x and lugar) then return nil end
  local direita, frente = omsi.vec.to_local(lugar.x, lugar.y, x, y, heading)
  local d = math.sqrt(direita * direita + frente * frente)
  local rua, situacao = C.pela_rota(lugar)
  if d >= 25 and rua and (situacao == "navigating" or situacao == "rerouting") then
    return rua, "navigation", situacao == "rerouting" and "Recalculando rota…" or "Siga a rota do GPS", true
  end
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
  return d, icone, texto, false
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
