# Economia nativa

O RotaSim tem uma economia própria, dentro do jogo, sem depender de plugin: uma
carteira só para todos os modos de transporte, com saldo guardado entre as sessões e
histórico separado por modo — ônibus, trólebus, bonde, trem, metrô, Motorista de App
(Uber) e Caminhoneiro. É o plugin oficial de economia
(`docs/examples/plugins/economia`) portado para dentro do jogo, com as mesmas regras
e os mesmos valores.

## Como usar

- A economia vem **ligada**. O saldo aparece na tela enquanto você dirige
  ("Economia: R$ … · hoje R$ …").
- **Esc → Economia** mostra e esconde o extrato: saldo, modo atual com tarifa e custo
  por km, o movimento de hoje e o líquido de cada modo (passageiros, viagens, km).
- Para desligar: **Configurações → Interface → Economia (nativa)**. Desligada, nada é
  lançado e o jogo fica como era.
- O livro-caixa fica em `economy.json`, na pasta de dados do jogo, no mesmo formato
  que o plugin salvava (`saldo` + `modos`).

## Como o dinheiro anda

| Modo | Receita | Custos |
| --- | --- | --- |
| **Ônibus / trólebus** | R$ 5 por passageiro que embarca; bônus de até R$ 20 ao cumprir a viagem, pela condução e pelo conforto | R$ 1,20/km (ônibus) ou R$ 0,90/km (trólebus); multa de R$ 2/min de atraso além de 3 minutos na saída do ponto (máx. R$ 50); abastecimento a R$ 6/L; reparo a R$ 5/min; batida (máx. R$ 50) |
| **Bonde** | R$ 6 por passageiro; mesmo bônus | R$ 1,50/km; mesma multa, serviço e batida |
| **Trem** | R$ 8 por passageiro; mesmo bônus | R$ 3,00/km; idem |
| **Metrô** | R$ 6 por passageiro; mesmo bônus | R$ 2,50/km; idem |
| **Motorista de App / Caminhoneiro** | o que o plugin `modos_de_jogo` pagar | o que o `modos_de_jogo` cobrar |

A tarifa é a **passagem média** de quem embarca — já contando passe e subsídio. Por
isso o bilhete vendido na catraca é só contado no histórico, sem somar o preço de
novo: seria cobrar o mesmo passageiro duas vezes. O custo por km é medido pela
posição, uma vez por segundo; salto grande (teleporte, troca de veículo) não é
cobrado. O modo do veículo vem do que o arquivo dele declara ou da forma dele (ver
[Transport modes](TRANSPORT_MODES.md)); veículo de dois modos entra pelo mais
específico.

## Relação com os plugins

- **Plugin `economia` instalado:** a economia nativa **fica de lado** enquanto ele
  estiver carregado — quem lança é o plugin, no livro e no painel dele, como antes.
  Assim nenhum passageiro, custo ou multa é contado duas vezes. Desinstale ou
  desligue o plugin para a nativa voltar a lançar.
- **Plugin `modos_de_jogo`:** continua igual. Cada pagamento ou multa da carteira
  Uber/caminhão dele é avisado pelo broadcast `economia_movimento`, e a economia
  nativa lança o valor uma única vez no mesmo livro-caixa. Sem o `modos_de_jogo`,
  esses dois modos simplesmente não têm movimento.
