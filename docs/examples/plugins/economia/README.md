# Economia: uma carteira para todos os modos

Um plugin Lua com a economia oficial do RotaSim (e do openOMSI): um livro-caixa só, com
saldo guardado entre as sessões e histórico separado por modo de transporte — ônibus,
trólebus, bonde, trem, metrô, Motorista de App (Uber) e Caminhoneiro.

> **A economia agora é nativa.** O jogo traz esta mesma economia dentro dele, sem
> plugin (ver [Economia nativa](../../../ECONOMY.md)). Este plugin continua
> funcionando para quem prefere o painel dele — e, enquanto ele estiver carregado, a
> economia nativa fica de lado para nada ser contado duas vezes.

## Instalar

1. Copie a pasta `economia` para a pasta `plugins` do jogo (o botão **Pasta de plugins**
   na página **Plugins** do launcher abre ela).
2. Em **Configurações → Geral**, desligue **Desativar plugins**.
3. Abra um mapa com um veículo. O painel aparece à direita; **Ctrl+Shift+E** mostra e
   esconde, e o menu de pausa (**Esc**) ganha a linha **Economia**.

Para o Uber e o caminhão entrarem no mesmo livro-caixa, instale também o plugin
[`modos_de_jogo`](../modos_de_jogo/README.md): é ele que gera as corridas e os fretes, e
cada pagamento ou multa dele é avisado a este plugin, que lança o valor uma única vez.

## Como o dinheiro anda

| Modo | Receita | Custos |
| --- | --- | --- |
| **Ônibus / trólebus** | tarifa do modo por passageiro que embarca; bônus ao cumprir a viagem, pela condução e pelo conforto | custo por km rodado; multa por atraso além de 3 minutos na saída do ponto; abastecimento por litro; reparo por minuto; batida |
| **Bonde** | idem, com a tarifa e o custo do bonde | idem |
| **Trem** | idem, com a tarifa e o custo do trem | idem |
| **Metrô** | idem, com a tarifa e o custo do metrô | idem |
| **Motorista de App** | o ganho líquido de cada corrida do `modos_de_jogo` (já sem a taxa do aplicativo, com gorjeta) | as multas que o `modos_de_jogo` cobrar |
| **Caminhoneiro** | o pagamento de cada frete do `modos_de_jogo` (com bônus de comboio, quando houver) | multas de radar, tacógrafo e frete abandonado, pelo `modos_de_jogo` |

A tarifa é a **passagem média** de quem embarca — já contando quem tem passe e o subsídio
da operadora. Por isso o bilhete vendido na catraca é só contado no histórico, sem somar
o preço dele de novo: seria cobrar o mesmo passageiro duas vezes.

O modo do veículo vem de `omsi.vehicle_transport()`: o que o arquivo do veículo declara
(`[bus_transport]`, `[tram_transport]`, `[railway_transport]`, `[metro_transport]`,
`[trolleybus_transport]`) ou, sem declaração, o que a forma dele diz — ver
[Transport modes](../../../TRANSPORT_MODES.md). Um veículo de dois modos entra pelo mais
específico (trólebus antes de ônibus; metrô, trem e bonde antes dos modos de rua). Num
jogo antigo, sem essa função, um veículo sobre trilhos usa a tabela do trem.

## O que é suportado de verdade, e o que é preparado

- **Ônibus, trólebus, bonde, trem e metrô**: suportados pelos eventos que o jogo já emite
  para o veículo do jogador — embarque de passageiros, bilhete vendido, fim de viagem,
  saída do ponto com atraso, abastecimento/reparo e batida — mais a distância rodada,
  medida pela posição. Vale para qualquer veículo desses modos, numa linha da tabela ou
  rodando livre (sem viagem da tabela, só não há bônus nem multa de atraso).
- **Uber e caminhão**: suportados através do `modos_de_jogo`, como descrito acima. Sem
  ele, não há corridas nem fretes para lançar — este plugin não gera pedidos por conta
  própria.
- **Preparado, ainda não**: receita de carga ferroviária, pedágio, aluguel de garagem/
  depósito, salário de funcionários e compra de veículos. O livro-caixa já separa os
  modos e guarda receita, custos, passageiros, bilhetes, viagens e km de cada um, então
  essas frentes entram como novos movimentos, sem mudar o formato guardado.

## Configurações

Nas configurações do plugin (botão **Tarifas e custos** no painel): tarifa por passageiro
e custo por km de cada modo de linha, bônus máximo por viagem, multa por minuto de atraso,
preço do litro, custo do reparo por minuto e os avisos na tela. Os valores padrão são
ponto de partida, não tabela oficial de nenhuma cidade — ajuste para o seu mapa.

O saldo pode ficar negativo: é o sinal de que a operação está dando prejuízo. Nada é
bloqueado por falta de saldo neste primeiro incremento.
