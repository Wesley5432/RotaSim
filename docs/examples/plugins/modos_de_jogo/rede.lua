-- plugins/modos_de_jogo/rede.lua: os modos numa sessão multiplayer (LAN ou servidor).
--
-- O plugin fala com ele mesmo nos jogos dos outros jogadores por omsi.lan.send: textos curtos
-- "MJ1;<tipo>;<campo>;<campo>…" (no máximo 120 caracteres, números inteiros). Quem não tem o
-- plugin ignora as mensagens. Os tipos:
--
--   st  status: modo, estado, nota×100, ganhos, corridas, fretes (a cada 5 s e a cada mudança)
--   of  uma corrida oferecida também aos motoristas de app perto do embarque (uber.lua)
--   pe  "quero esta corrida", ao jogador que a ofereceu
--   tk  a corrida ficou com o jogador tal (quem ofereceu decide: o primeiro pedido leva)
--   cv  convite para comboio: o mesmo frete para outro caminhoneiro (caminhao.lua)
--   en  um frete de comboio foi entregue (os dois ganham bônus se entregarem perto no tempo)

local R = {}

local PREFIXO = "MJ1"
local tratadores = {}   -- tipo -> fn(de, campos)
local jogadores = {}    -- id -> { nome, modo, estado, nota, ganhos, corridas, fretes, visto }
local status_de = nil   -- fn() -> modo, estado, nota, ganhos, corridas, fretes
local ultimo_status = nil
R.anunciar = false

function R.ativo()
  local ok, sim = pcall(omsi.lan.active)
  return ok and sim == true
end

--- O id deste jogador na sessão (o host é 1) e o nome.
function R.eu()
  local ok, id, nome = pcall(omsi.lan.me)
  if ok then return id, nome end
  return nil
end

--- Os outros jogadores, como omsi.lan.players os dá.
function R.outros()
  if not R.ativo() then return {} end
  local ok, lista = pcall(omsi.lan.players)
  return ok and lista or {}
end

function R.nome(id)
  for _, p in ipairs(R.outros()) do
    if p.id == id then return p.name end
  end
  return jogadores[id] and jogadores[id].nome or ("Jogador " .. tostring(id))
end

local function campo(v)
  if type(v) == "number" then
    return tostring(math.floor(v + 0.5))
  end
  return (tostring(v or ""):gsub("[;|\r\n]", " "))
end

--- Manda uma mensagem a um jogador (`para` o id; 0: a todos).
function R.enviar(para, tipo, ...)
  if not R.ativo() then return false end
  local partes = { PREFIXO, tipo }
  for _, v in ipairs({ ... }) do partes[#partes + 1] = campo(v) end
  local texto = table.concat(partes, ";")
  if #texto > 120 then
    omsi.warn("mensagem de rede longa demais: " .. texto)
    return false
  end
  local ok, r = pcall(omsi.lan.send, para, texto)
  return ok and r ~= false
end

function R.on(tipo, fn)
  tratadores[tipo] = fn
end

--- Uma mensagem de outro jogador (o evento lan_message).
function R.receber(de, texto)
  if type(texto) ~= "string" then return end
  local campos = {}
  for parte in (texto .. ";"):gmatch("([^;]*);") do campos[#campos + 1] = parte end
  if campos[1] ~= PREFIXO then return end
  local tipo = campos[2]
  table.remove(campos, 1)
  table.remove(campos, 1)
  if tipo == "st" then
    jogadores[de] = {
      nome = R.nome(de), modo = campos[1], estado = campos[2],
      nota = (tonumber(campos[3]) or 500) / 100, ganhos = tonumber(campos[4]) or 0,
      corridas = tonumber(campos[5]) or 0, fretes = tonumber(campos[6]) or 0, visto = omsi.time(),
    }
    return
  end
  local fn = tratadores[tipo]
  if fn then
    local ok, erro = pcall(fn, de, campos)
    if not ok then omsi.warn("rede " .. tostring(tipo) .. ": " .. tostring(erro)) end
  end
end

function R.saiu(id)
  jogadores[id] = nil
  local fn = tratadores["saiu"]
  if fn then pcall(fn, id) end
end

-- ---------------------------------------------------------------------------------------
-- Status e ranking

function R.definir_status(fn)
  status_de = fn
end

--- Manda o status a todos (só quando mudou, ou com `forcar`).
function R.status(forcar)
  if not (status_de and R.ativo()) then return end
  local modo, estado, nota, ganhos, corridas, fretes = status_de()
  local texto = table.concat({ modo, estado, campo(nota * 100), campo(ganhos), campo(corridas), campo(fretes) }, ";")
  if forcar or texto ~= ultimo_status then
    ultimo_status = texto
    R.enviar(0, "st", modo, estado, nota * 100, ganhos, corridas, fretes)
  end
end

--- Os jogadores com o plugin, do que mais ganhou ao que menos.
function R.ranking()
  local lista = {}
  local agora = omsi.time()
  for id, j in pairs(jogadores) do
    if agora - j.visto < 30 then
      j.id = id
      j.nome = R.nome(id)
      lista[#lista + 1] = j
    end
  end
  table.sort(lista, function(a, b) return a.ganhos > b.ganhos end)
  return lista
end

--- Quantos outros jogadores estão no modo `modo` agora.
function R.no_modo(modo)
  local n = 0
  for _, j in ipairs(R.ranking()) do
    if j.modo == modo then n = n + 1 end
  end
  return n
end

--- Uma linha no chat da sessão, se o jogador quiser anunciar.
function R.chat(texto)
  if R.anunciar and R.ativo() then pcall(omsi.lan.chat, texto) end
end

--- Um número de oferta ou frete único na sessão: o id do jogador e um contador.
local contador = omsi.util.random(1, 900)
function R.novo_id()
  contador = (contador % 99999) + 1
  return (R.eu() or 1) * 100000 + contador
end

function R.dono(id_oferta)
  return math.floor((tonumber(id_oferta) or 0) / 100000)
end

return R
