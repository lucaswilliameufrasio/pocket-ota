# Pocket OTA

Servidor de atualização over-the-air para apps que carregam o JavaScript como dado — hoje os três
toys NitroUI (`RoletaDeBar`, `RachaDeDigitacao`, `MpcDeBolso`). Só bytecode viaja: **código nativo
nunca**, porque loja não permite.

## Arquitetura

Três serviços, cada um com um trabalho que justifica existir separado:

| Serviço | Stack | Papel |
|---|---|---|
| `artifactd` | Rust (axum) | plano de artefatos: recebe o `.hbc`, calcula sha256, grava no S3 e serve com cache imutável |
| `api` | **Laravel (PHP)** — pendente de migração | plano de controle: apps, canais, releases, resolução de manifesto e trava por versão nativa |
| `admin` | Svelte + Vite | painel: publica, lista e remove releases |

> **Dívida registrada (#1):** o pedido era [Laravel for Rust](https://github.com/laravel/rust), o framework
> full-stack em Rust, e a entrega saiu em PHP Laravel. O contrato (`docs/contract.md`) não muda com a
> migração — muda a implementação. O `artifactd` fica como está até decidirmos se o framework cobre o
> plano de artefatos.

O S3 local é o [floci](https://floci.io) (`floci/floci:latest`), então nada toca AWS de verdade em
desenvolvimento. O mesmo SDK do Rust aponta para S3 real trocando só as variáveis de ambiente.

```
cliente ──GET /v1/apps/{app}/manifest/{platform}──► api (Laravel)
                                                     │  escolhe a maior versão publicada
                                                     │  que aceita o build nativo do cliente
                                                     ▼
                                               artifactd ──► S3 (floci / AWS)
cliente ──GET /artifacts/{sha256}───────────────────►
```

O download do bundle nunca passa por PHP: o manifesto entrega a URL do `artifactd` direto.

## Contrato

Detalhado em [`docs/contract.md`](docs/contract.md). Em resumo:

```json
GET /v1/apps/roleta/manifest/ios?native=7&version=1.1.0&channel=stable
200 {
  "app": "roleta", "platform": "ios", "channel": "stable",
  "version": "1.2.0",
  "sha256": "85cb60…",
  "size": 8888,
  "minNative": 7,
  "mandatory": false,
  "notes": "corrige o giro travado",
  "publishedAt": "2026-12-06T22:36:46Z",
  "url": "http://10.99.99.134:8090/artifacts/85cb60….hbc",
  "signature": { "alg": "ed25519", "kid": "k1", "value": "KSUV6C9…" }
}
204 // já está na versão corrente, ou nada compatível com o build nativo
```

Regras:

- **cadastro prévio**: app, plataforma e canal precisam existir no registro de apps. Publicar com um
  slug digitado errado devolve `422` com o campo `app` — não cria um app fantasma.
- **trava nativa**: `minNative` > build do cliente não aparece no manifesto. Mudança nativa exige
  build na loja; o OTA recusa entregar um bundle que espera binário novo.
- **monotônico**: o manifesto resolve a maior versão publicada no canal; republicar a mesma versão
  sobrescreve.
- **rollback = delete**: remover a release ruim devolve os clientes à anterior.
- **conteúdo endereçado**: a chave no S3 é o sha256 do arquivo, e o `artifactd` devolve
  `cache-control: immutable`. Republicar bytes idênticos não duplica nada. O download recalcula o
  hash: objeto corrompido vira erro no read, não bundle truncado no aparelho.
- **manifesto assinado**: Ed25519 sobre `app`, `platform`, `channel`, `version`, `sha256`, `size`,
  `minNative`, `mandatory`, `publishedAt` e o hash das notas. O app fixa a chave pública e recusa o
  que não fechar — host ou CDN comprometido não consegue empurrar bytecode.
- **superfície de escrita fechada**: upload, listagem e remoção no `artifactd` exigem Bearer; o
  `GET /artifacts/{sha256}` continua público para os aparelhos.
- **retenção**: `php artisan ota:gc` apaga artefato órfão com carência de 30 dias (dry-run por
  padrão).

## Versões

Pinadas em `mise.toml` (dev) e por digest (containers). Fonte: upstream consultado em 2026-12-06.

| Componente | Versão | Por quê |
|---|---|---|
| Rust | **1.100.1** | stable do canal oficial no dia; `rust-toolchain.toml` no `artifactd` |
| PHP / Laravel | **8.6** / **13.45.0** | imagem `php:8.6-cli` pinada por digest |
| Svelte | **5.60.2** | última do lock |
| Vite | **7.3.8** | a 8.4.1 é a última; segurada até validar o plugin `@sveltejs/vite-plugin-svelte` |
| Node / pnpm | **26.14.0** / **12.16.1** | LTS atual do Node |
| floci | `floci/floci` por **digest** | `latest` não é versão |
| Bases de build | `rust:1.100-slim`, `debian:stable-slim`, `php:8.6-cli`, `composer:2` por **digest** | rebuild reproduzível |

```sh
mise install          # rust, node, pnpm
docker compose build  # confere os digests
```

## Rodar

```sh
docker compose up -d --build
```

- artifactd: http://localhost:8090
- api: http://localhost:8080 (`/v1/...`)
- admin: `cd services/admin && pnpm install && pnpm dev` → http://localhost:5173

O compose publica a API em **8080** no host (o container continua em 8000): a 8000 é bloqueada por
firewall nesta rede. Ajuste `OTA_ARTIFACTS_BASE` no `.env` da raiz para o IP que o aparelho alcança.

Para o aparelho, o `artifactd` precisa estar acessível no IP da máquina, não em `localhost`:

```sh
printf 'OTA_ARTIFACTS_BASE=http://192.168.0.10:8090\n' > .env
docker compose up -d api
```

## Validado

Em **2026-12-07**, com o app real (`RoletaDeBar`), build de *release* em simulador iOS e emulador
Android — não em teste unitário:

- manifesto assinado (`kid k1`) servido e **verificado dentro do Hermes** nas duas plataformas;
  aceitou a `1.6.0` (76 KB), conferiu `sha256`, mostrou a faixa e, ao reabrir, rodou o bundle novo;
- **manifesto assinado por outra chave com o mesmo `kid`**: a verificação local devolve
  `signature does not match the manifest` e o app **não** oferece atualização — fica na versão atual.
  Depois o segredo original foi restaurado e a release de teste removida;
- **bundle velho de outro framework não derruba mais o Android**: o loader descarta o arquivo e cai no
  bundle embutido. Antes o processo morria com `FATAL EXCEPTION … Rebuild the app and its bytecode`,
  ou seja, sem UI para se recuperar;
- `ota:gc`: artefato órfão apagado com `--apply` e o `GET` correspondente passou a `404`;
- `artifactd`: upload/list/delete sem token → `401`; `GET /artifacts/{sha256}` segue público;
- `503` quando a API está sem `OTA_SIGNING_KEY`, em vez de servir manifesto que o app recusaria.

Testes automatizados: **6 PHPUnit** (assinatura, adulteração, sem chave, `204`, chave pública, layout
do payload), **11 bun** (o mesmo vetor assinado pelo PHP, adulteração, `kid`/`alg` desconhecido) e
**2 Rust** (caminho do sha256, comparação de token).

O fluxo anterior (cadastro, `minNative`, rollback por delete, artefato endereçado) segue coberto em
`docs/contract.md`.

## O que falta

- **migrar a `api` para Laravel for Rust** (#1): hoje é PHP. Mesmo contrato, e vale reavaliar se o
  `artifactd` continua separado.
- **autoria**: hoje o registro não guarda quem cadastrou/publicou; com mais de um operador isso vira
  auditoria obrigatória.
- **auth de produção**: token único de admin; o certo é OIDC ou chave por app com escopo.
- **CDN**: o `artifactd` serve direto. Em produção, atrás de CDN com o mesmo cache imutável.
- **métricas de adoção**: saber quantos clientes pegaram cada versão exige um evento do app.
- **pós-quântico**: Ed25519 hoje; `alg`/`kid` no manifesto deixam ML-DSA (iOS 26 / Android 17) entrar
  como rotação de chave, sem redesenho. O porquê está em `docs/contract.md`.

## Licença

MIT.
