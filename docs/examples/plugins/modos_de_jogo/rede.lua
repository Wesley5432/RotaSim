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

-- ---------------------------------------------------------------------------------------
-- Validação: o que chega da rede vem de outro computador, e um jogador pode mandar o que
-- quiser. Todo número é conferido (presente, finito, na faixa) antes de ser usado.

local MODOS_VALIDOS = { onibus = true, uber = true, caminhao = true }

--- O campo `i` como número entre `min` e `max` (inteiro com `inteiro`), ou nil.
function R.num(campos, i, min, max, inteiro)
  local s = campos[i]
  if type(s) ~= "string" or #s > 16 or not s:match("^%-?%d+%.?%d*$") then return nil end
  local v = tonumber(s)
  if not v or v ~= v or v < min or v > max then return nil end
  if inteiro and v ~= math.floor(v) then return nil end
  return v
end

--- Os campos 1..#faixas, cada um {min, max, inteiro}; nil se qualquer um não servir.
function R.nums(campos, faixas)
  local n = {}
  for i, f in ipairs(faixas) do
    n[i] = R.num(campos, i, f[1], f[2], f[3])
    if n[i] == nil then return nil end
  end
  return n
end

--- Faixas comuns: um id de oferta ou frete, uma coordenada do mapa.
R.ID = { 100000, 99999999999, true }
R.COORD = { -10000000, 10000000 }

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
    local modo, estado = campos[1], campos[2]
    if not MODOS_VALIDOS[modo] or type(estado) ~= "string" or not estado:match("^[%a_]+$") or #estado > 16 then
      return
    end
    local nota = R.num(campos, 3, 0, 500, true)
    local ganhos = R.num(campos, 4, -1000000000, 1000000000, true)
    local corridas = R.num(campos, 5, 0, 10000000, true)
    local fretes = R.num(campos, 6, 0, 10000000, true)
    if not (nota and ganhos and corridas and fretes) then return end
    jogadores[de] = {
      nome = R.nome(de), modo = modo, estado = estado, nota = nota / 100, ganhos = ganhos,
      corridas = corridas, fretes = fretes, visto = omsi.time(),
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
