-- celular.lua: o celular do motorista, na tela do navegador do jogo.
--
-- O navegador (Shift+N) vira um celular com o app do modo: a barra de cima (hora, sinal,
-- bateria), o app com os ganhos de hoje, o mapa do navegador com as ruas e, por cima dele, a
-- seta para o lugar aonde ir, a distância e para quem é. Nos dois modos:
--
--   Motorista de App   o embarque do passageiro, depois o destino da corrida
--   Caminhoneiro       a coleta da carga, depois a entrega
--
-- Num jogo que tem `omsi.map.navigate`, o navegador também traça a rota pelas ruas até lá e
-- a distância é a do caminho; num jogo mais antigo a seta e a distância são em linha reta.
-- Precisa do navegador com a tela inteira para plugins (`omsi.ui.version` 6 ou mais).

local C = require("comum")
local ui = omsi.ui

local K = {}

local PAINEL = "celular"
local versao = (ui and ui.version) or 0
local tem_rota = omsi.map and type(omsi.map.navigate) == "function"
local rota = nil -- o lugar que este plugin pediu ao navegador: { x, y, nome }
local mostrando = false

K.ligado = true -- (configuração "celular")

--- O jogo mostra o celular? (o navegador com a tela inteira para plugins)
function K.disponivel()
  return versao >= 6
end

--- Leva o navegador até o alvo (ou tira a rota, sem alvo). Só pede de novo quando o alvo muda.
local function navegar(alvo)
  if not tem_rota then return end
  local l = alvo and alvo.lugar
  if l then
    local nome = alvo.titulo .. " · " .. (l.nome or "")
    if not (rota and rota.x == l.x and rota.y == l.y and rota.nome == nome) then
      if pcall(omsi.map.navigate, l.x, l.y, nome) then
        rota = { x = l.x, y = l.y, nome = nome }
      end
    end
  elseif rota then
    pcall(omsi.map.stop_navigating)
    rota = nil
  end
end

--- A distância pelo caminho, quando o navegador segue a rota que este plugin pediu.
local function pelo_caminho(l)
  if not (tem_rota and rota and rota.x == l.x and rota.y == l.y) then return nil end
  local ok, n = pcall(omsi.map.navigation)
  if not (ok and n and math.abs((n.x or 0) - l.x) < 1 and math.abs((n.y or 0) - l.y) < 1) then
    return nil
  end
  return n.distance, n.status
end

local function cartao(place, filhos, largura)
  return { place = place, width = largura, background = "#14161AE6", children = filhos }
end

--- O bloco "para onde ir": seta, distância, o que fazer lá e o nome do lugar.
local function rumo(alvo)
  local l = alvo.lugar
  local d, icone, texto = C.rumo(l)
  if not d then return nil end
  local rua, situacao = pelo_caminho(l)
  if situacao == "rerouting" then
    texto = "Recalculando rota…"
  elseif situacao == "unreachable" then
    texto = "Sem rota pelas ruas: siga a seta"
  end
  local quanto = omsi.fmt.distance(rua or d) .. (rua and "" or " (reta)")
  if d < 25 then quanto = "Chegou" end
  return {
    seta = { type = "row", gap = 8, children = {
      { type = "icon", name = icone, size = 30, color = alvo.cor },
      { type = "text", text = quanto .. "\n" .. texto, weight = "bold", wrap = false },
    } },
    lugar = {
      { type = "text", text = alvo.titulo, weight = "bold", color = alvo.cor, wrap = false },
      { type = "text", text = l.nome or "", size = 12, wrap = false },
    },
  }
end

local function relogio()
  local h = C.hora()
  return string.format("%02d:%02d", math.floor(h) % 24, math.floor(h * 60) % 60)
end

local function tela(app)
  local largura = ui.dock() or 300
  local filhos = {
    -- a barra do celular
    { type = "row", gap = 4, children = {
      { type = "text", text = relogio(), size = 12, weight = "bold", grow = true },
      { type = "icon", name = "signal_cellular_alt", size = 14, color = "#C8C8C8" },
      { type = "icon", name = "wifi", size = 14, color = "#C8C8C8" },
      { type = "icon", name = "battery_full", size = 14, color = "#C8C8C8" },
    } },
    -- o app
    { type = "row", children = {
      { type = "icon", name = app.icone, size = 22, color = app.cor },
      { type = "text", text = app.nome, weight = "bold", grow = true, wrap = false },
      { type = "badge", text = C.reais(app.ganhos), color = "#2E7D32" },
    } },
  }
  local r = app.alvo and rumo(app.alvo)
  local mapa = { type = "map", height = math.floor(math.max(180, math.min(420, largura * 0.9))) }
  if versao >= 8 then
    mapa.cards = false
    mapa.overlay = {
      cartao("top_right", { { type = "text", text = string.format("%.0f km/h", omsi.speed() or 0), weight = "bold", wrap = false } }),
    }
    if r then
      table.insert(mapa.overlay, 1, cartao("top_left", { r.seta }))
      table.insert(mapa.overlay, cartao("bottom_left", r.lugar, largura - 40))
    end
  end
  filhos[#filhos + 1] = mapa
  if r and versao < 8 then
    filhos[#filhos + 1] = r.seta
    for _, e in ipairs(r.lugar) do filhos[#filhos + 1] = e end
  end
  if app.linha ~= "" then
    filhos[#filhos + 1] = { type = "text", text = app.linha, size = 12, color = "#C8C8C8" }
  end
  if app.botoes then
    local linha = { type = "row", children = {} }
    for _, b in ipairs(app.botoes) do
      linha.children[#linha.children + 1] = { type = "button", id = b[1], text = b[2], icon = b[3], grow = true }
    end
    filhos[#filhos + 1] = linha
  end
  return { anchor = "navigator", frame = true, grab = true, padding = 10, gap = 8, background = "#0E0F12", children = filhos }
end

--- Mostra o celular com o app do modo `m` (o módulo ativo), ou o guarda (sem modo).
function K.atualizar(m)
  local app = m and K.ligado and K.disponivel() and m.app and m.app()
  if not app then
    navegar(nil)
    if mostrando then
      ui.remove(PAINEL)
      mostrando = false
    end
    return
  end
  navegar(app.alvo)
  local ok, porque = ui.set(PAINEL, tela(app))
  if ok then
    mostrando = true
  elseif porque then
    omsi.warn("celular: " .. tostring(porque))
  end
end

K.PAINEL = PAINEL
return K
