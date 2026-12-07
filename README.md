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
  "version": "1.2.0",
  "sha256": "85cb60…",
  "size": 8888,
  "url": "http://10.99.99.134:8090/artifacts/85cb60….hbc",
  "mandatory": false,
  "minNative": 7,
  "notes": "corrige o giro travado",
  "publishedAt": "2026-12-06T22:36:46Z"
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
  `cache-control: immutable`. Republicar bytes idênticos não duplica nada.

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

Fluxo completo exercitado localmente em 2026-12-06, com o `main.hbc` real de um build de release do
`RoletaDeBar` (8.888 bytes):

- upload → `{"sha256":"85cb6017…","size":8888}`
- publicar `1.1.0` → `201` com URL do artefato
- manifesto para cliente `1.0.0`/`native 1` → `200` com `1.1.0`
- manifesto para `native 0` → `204` (trava nativa funcionando)
- manifesto para cliente já em `1.1.0` → `204`
- download pelo URL do manifesto → sha256 igual e `cmp` idêntico ao bytecode do build
- sem token → `401`; artefato inexistente → `422`
- app com typo no publish (`rolet`) → `422` com `errors.app`
- plataforma não declarada (`mpc`/`android`) → `422` com `errors.platform`
- app inexistente no manifesto → `404`; plataforma não declarada → `404`; canal não declarado → `422`
- acesso do Mac (10.99.99.134) ao artifactd e à API → `200`

## O que falta

- **migrar a `api` para Laravel for Rust** (#1): hoje é PHP. Mesmo contrato, e vale reavaliar se o
  `artifactd` continua separado.
- **autoria**: hoje o registro não guarda quem cadastrou/publicou; com mais de um operador isso vira
  auditoria obrigatória.
- **integração no cliente**: módulo nativo de escrita do bundle + escolha do arquivo no launch +
  tela de "atualização pronta". É o próximo bloco, e o mesmo código precisa valer para Android.
- **auth de produção**: token único de admin; o certo é OIDC ou chave por app com escopo.
- **CDN**: o `artifactd` serve direto. Em produção, atrás de CDN com o mesmo cache imutável.
- **métricas de adoção**: saber quantos clientes pegaram cada versão exige um evento do app.
- **assinatura do manifesto**: hoje o cliente confia em HTTPS + sha256 do artefato; assinar o
  manifesto (Ed25519) fecha a cadeia mesmo com host comprometido.
- **retenção**: nada apaga artefatos órfãos ainda.
- **integridade do manifesto**: o `HEAD` no publish confirma que o artefato existe, mas o manifesto
  não revalida no read. Se o storage perder um objeto, o cliente recebe `502` até republicar — foi o
  que aconteceu quando o `floci` rodou sem volume (corrigido: `floci-data`).

## Licença

MIT.
