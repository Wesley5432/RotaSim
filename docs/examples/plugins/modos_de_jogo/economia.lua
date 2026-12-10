-- plugins/modos_de_jogo/economia.lua: o dinheiro que entra e o que sai, nos três modos.
--
-- Cada real que entra ou sai passa por aqui (E.lancar), na sua categoria: o extrato do dia
-- (desta sessão de jogo), os totais da carreira e os últimos lançamentos. Com a economia
-- ligada (a configuração "economia"), rodar custa:
--
--   combustível   o diesel que o tanque gasta (o do script do veículo) ao preço do litro; num
--                 veículo cujo tanque não muda, uma estimativa pelo peso dele e pelos km
--   desgaste      pneus, freios e óleo, por km, maiores num veículo mais pesado
--   oficina       o conserto (pelos minutos que o jogo diz que levou) e a lavagem pedidos no
--                 menu do jogo
--   seguro        a franquia de uma batida grave (acima de 50 kJ)
--
-- A carga de um caminhão aumenta o consumo e o desgaste (o fator que o modo dá a E.passo).

local C = require("comum")
local ui = omsi.ui

local E = {}

local cfg = {}

--- As categorias, na ordem do extrato: o nome e se é entrada.
local CATEGORIAS = {
  { "servico", "Km em serviço", true },
  { "passagens", "Passagens", true },
  { "pontualidade", "Pontualidade e viagens", true },
  { "corridas", "Corridas", true },
  { "fretes", "Fretes", true },
  { "bonus", "Bônus", true },
  { "combustivel", "Combustível", false },
  { "manutencao", "Desgaste e pneus", false },
  { "oficina", "Oficina", false },
  { "seguro", "Seguro", false },
  { "multas", "Multas", false },
}
local NOME = {}
for _, c in ipairs(CATEGORIAS) do NOME[c[1]] = c[2] end

local dados = omsi.storage.get("economia") or {}
dados.totais = dados.totais or {}
dados.historico = dados.historico or {}
dados.litros = dados.litros or 0
local sessao = {} -- categoria -> soma desta sessão (entradas positivas, saídas negativas)
local MAX_HISTORICO = 12

local function salvar()
  omsi.storage.set("economia", dados)
end

function E.configurar(c)
  cfg = c
end

--- A economia está ligada? (sem ela, só entra o que os modos pagam, como antes)
function E.ligada()
  return cfg.economia ~= false
end

--- Põe na carteira `valor` (negativo: tira) na categoria `cat`; com `texto`, também entra nos
--- últimos lançamentos.
function E.lancar(cat, valor, texto)
  valor = tonumber(valor) or 0
  if valor == 0 or valor ~= valor then return end
  local antes = C.saldo()
  C.pagar(valor)
  sessao[cat] = (sessao[cat] or 0) + valor
  dados.totais[cat] = (dados.totais[cat] or 0) + valor
  if texto then
    table.insert(dados.historico, 1, { h = C.hora(), cat = cat, v = valor, t = texto })
    while #dados.historico > MAX_HISTORICO do table.remove(dados.historico) end
  end
  salvar()
  if antes >= 0 and C.saldo() < 0 then
    ui.toast("A carteira ficou negativa. Trabalhe para pagar as contas!", {
      title = "Economia", icon = "account_balance_wallet", color = "#C62828", seconds = 7,
    })
  end
end

--- Uma multa (sempre cobrada, como antes da economia).
function E.multa(valor, texto)
  E.lancar("multas", -math.abs(valor), texto)
end

--- O resultado desta sessão: o que entrou menos o que saiu.
function E.liquido()
  local s = 0
  for _, v in pairs(sessao) do s = s + v end
  return s
end

--- O que saiu nesta sessão (um número positivo).
function E.despesas()
  local s = 0
  for cat, v in pairs(sessao) do
    if v < 0 and cat ~= "multas" then s = s - v end
  end
  return s
end

function E.sessao(cat)
  return sessao[cat] or 0
end

-- ---------------------------------------------------------------------------------------
-- O custo de rodar

local ultimo_tanque = nil   -- os litros no tanque no quadro anterior
local tanque_vivo = false   -- o tanque deste veículo gasta (o script conta o diesel)
local sem_queda_km = 0      -- km rodados sem o tanque baixar
local estimado = false      -- o tanque não muda: o diesel é estimado pelos km
local estimativa_pendente = 0
local litros, desgaste = 0, 0 -- ainda não cobrados (litros; reais de desgaste)
local desde_cobranca = 0
local ultima_franquia = -math.huge

--- A massa do veículo em toneladas (12 t sem informação: um ônibus).
local function massa_t()
  local m = omsi.bus.mass and omsi.bus.mass() or nil
  if not m or m <= 0 then m = 12000 end
  return m / 1000
end

--- Litros por km de um veículo de `t` toneladas: um carro ~0,1, um ônibus ~0,36.
function E.litros_por_km(t)
  t = t or massa_t()
  return 0.06 + t * 0.025
end

--- Reais por km de pneus, freios e óleo de um veículo de `t` toneladas.
function E.desgaste_por_km(t)
  t = t or massa_t()
  return (0.05 + t * 0.02) * (cfg.desgaste or 100) / 100
end

--- O diesel e o desgaste de `km` km com `toneladas` de carga a mais: o que um frete vai custar.
function E.custo_estimado(km_viagem, toneladas)
  local t = massa_t()
  local fator = 1 + (toneladas or 0) / t * 0.6
  return km_viagem * (E.litros_por_km(t) * (cfg.diesel or 6.2) + E.desgaste_por_km(t)) * fator
end

local function cobrar()
  if litros > 0.001 then
    dados.litros = dados.litros + litros
    E.lancar("combustivel", -litros * (cfg.diesel or 6.2))
  end
  if desgaste > 0.00001 then
    E.lancar("manutencao", -desgaste)
  end
  litros, desgaste, desde_cobranca = 0, 0, 0
end

--- Esquece o tanque: o próximo quadro com a economia ligada parte do que houver nele.
local function esquecer_tanque()
  ultimo_tanque, tanque_vivo, sem_queda_km, estimado, estimativa_pendente = nil, false, 0, false, 0
end
local km_rodados = 0 -- km desde a última cobrança (para cobrar a cada km)

--- Um quadro rodando: o diesel que o tanque gastou e os km; `fator` (1 sem carga) aumenta os
--- dois. Cobra a cada km ou meio minuto, sem aviso (o extrato mostra).
function E.passo(dt, fator)
  if not E.ligada() then
    -- (desligada agora: o que rodou ligada é cobrado, e o tanque esquecido)
    if ultimo_tanque or litros > 0 or desgaste > 0 or estimativa_pendente > 0 then
      E.trocou_veiculo()
    end
    return
  end
  if not omsi.has_vehicle() then return end
  fator = fator or 1
  local metros = math.abs(omsi.speed() or 0) / 3.6 * dt
  if metros > 200 then metros = 0 end -- (um salto: teletransporte, não estrada)
  local d = metros / 1000
  -- (o desgaste ao preço do veículo deste quadro: trocar de veículo não muda o já rodado)
  desgaste = desgaste + d * fator * E.desgaste_por_km()
  km_rodados = km_rodados + d
  local tanque = omsi.bus.fuel()
  if tanque then
    if ultimo_tanque and tanque < ultimo_tanque and ultimo_tanque - tanque < 2 then
      litros = litros + (ultimo_tanque - tanque) * fator
      tanque_vivo, sem_queda_km = true, 0
      if estimado then estimado = false end
      estimativa_pendente = 0
    else
      sem_queda_km = sem_queda_km + d
    end
    ultimo_tanque = tanque
  else
    sem_queda_km = sem_queda_km + d
  end
  if not tanque_vivo then
    local l = d * E.litros_por_km() * fator
    if estimado then
      litros = litros + l
    else
      -- (até saber: um tanque que gasta baixa em menos de 3 km)
      estimativa_pendente = estimativa_pendente + l
      if sem_queda_km > 3 or not tanque then
        estimado = true
        litros = litros + estimativa_pendente
        estimativa_pendente = 0
      end
    end
  end
  desde_cobranca = desde_cobranca + dt
  if km_rodados >= 1 or (desde_cobranca >= 30 and (desgaste > 0 or litros > 0)) then
    km_rodados = 0
    cobrar()
  end
end

--- O veículo mudou (ou a economia foi desligada): o que ele rodou é cobrado, com o diesel
--- estimado de um tanque que não chegou a mostrar se gasta, e o tanque é esquecido.
function E.trocou_veiculo()
  if not tanque_vivo then
    litros = litros + estimativa_pendente
  end
  cobrar()
  km_rodados = 0
  esquecer_tanque()
end

local function aviso(texto, icone, cor)
  ui.toast(texto, { title = "Economia", icon = icone, color = cor or "#C62828", seconds = 6 })
end

--- Um serviço do jogo no veículo (o evento "service").
function E.servico(tipo, por, quanto)
  if tipo == "reset" or tipo == "teleport" then
    ultimo_tanque = nil
    return
  end
  if not E.ligada() or por == "host" then return end
  if tipo == "refuel" then
    -- (o diesel já foi cobrado conforme o tanque baixou)
    ultimo_tanque = nil
  elseif tipo == "wash" then
    local v = cfg.lavagem or 35
    E.lancar("oficina", -v, "Lavagem")
    aviso("Lavagem: -" .. C.reais(v), "local_car_wash", "#1565C0")
  elseif tipo == "repair" then
    local minutos = math.max(0, tonumber(quanto) or 0)
    local v = 80 + minutos * 4 * massa_t() / 12
    E.lancar("oficina", -v, string.format("Conserto (%.0f min)", minutos))
    aviso("Oficina: conserto por " .. C.reais(v), "build")
  end
end

--- Uma batida: a grave (acima de 50 kJ) paga a franquia do seguro, uma vez a cada 30 s.
function E.batida(kj)
  if not E.ligada() or (kj or 0) <= 50 then return end
  local agora = omsi.time()
  if agora - ultima_franquia < 30 then return end
  ultima_franquia = agora
  local v = cfg.franquia or 400
  E.lancar("seguro", -v, string.format("Franquia do seguro (%.0f kJ)", kj))
  aviso("Batida grave: franquia do seguro de " .. C.reais(v), "car_crash")
end

-- ---------------------------------------------------------------------------------------
-- O extrato

local function linha(a, b, cor, tamanho)
  return { type = "row", align = "between", children = {
    { type = "text", text = a, color = "#C8C8C8", size = tamanho },
    { type = "text", text = b, weight = "bold", color = cor, size = tamanho },
  } }
end

--- As linhas do extrato desta sessão, para um painel: cada categoria que mexeu e o resultado.
function E.extrato(tamanho)
  local filhos = {}
  for _, c in ipairs(CATEGORIAS) do
    local v = sessao[c[1]]
    if v and math.abs(v) >= 0.005 then
      filhos[#filhos + 1] = linha(c[2], C.reais(v), v >= 0 and "#81C784" or "#E57373", tamanho)
    end
  end
  if #filhos == 0 then
    filhos[1] = { type = "text", text = "Nada no extrato ainda.", color = "#9E9E9E", size = tamanho }
  end
  local l = E.liquido()
  filhos[#filhos + 1] = linha("Resultado de hoje", C.reais(l), l >= 0 and "#81C784" or "#E57373", tamanho)
  return filhos
end

--- Os últimos lançamentos, para a tabela do menu de modos: { hora, o quê, valor }.
function E.ultimos(n)
  local linhas = {}
  for i, h in ipairs(dados.historico) do
    if i > (n or 6) then break end
    linhas[#linhas + 1] = {
      string.format("%02d:%02d", math.floor(h.h) % 24, math.floor(h.h * 60) % 60),
      h.t, C.reais(h.v),
    }
  end
  return linhas
end

--- Os totais da carreira: o que entrou, o que saiu e os litros de diesel.
function E.totais()
  local entrou, saiu = 0, 0
  for _, v in pairs(dados.totais) do
    if v >= 0 then entrou = entrou + v else saiu = saiu - v end
  end
  return entrou, saiu, dados.litros
end

E.NOME = NOME
return E
