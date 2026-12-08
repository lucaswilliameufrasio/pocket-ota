# Pocket OTA

Servidor de atualização over-the-air para apps que carregam o JavaScript como dado — hoje os três
toys NitroUI (`RoletaDeBar`, `RachaDeDigitacao`, `MpcDeBolso`). Só bytecode viaja: **código nativo
nunca**, porque loja não permite.

## Arquitetura

Três serviços, cada um com um trabalho que justifica existir separado:

| Serviço | Stack | Papel |
|---|---|---|
| `artifactd` | Rust (axum) | plano de artefatos: recebe o `.hbc`, calcula sha256, grava no S3 e serve com cache imutável |
| `api` | **Laravel for Rust** (beta, Axum + Tokio) | plano de controle: apps, canais, releases, resolução de manifesto, trava por versão nativa e assinatura Ed25519 |
| `admin` | Svelte + Vite | painel: publica, lista e remove releases |

A `api` nasceu em PHP Laravel e foi migrada para [Laravel for Rust](https://github.com/laravel/rust)
(issue #1) com o **contrato intacto**: mesmos endpoints, mesmas regras, mesma assinatura. O
`artifactd` continua separado porque o plano de artefatos é outro trabalho (upload, hash, S3) e não
se beneficia do framework de aplicação.

O S3 local é o [floci](https://floci.io) (`floci/floci:latest`), então nada toca AWS de verdade em
desenvolvimento. O mesmo SDK do Rust aponta para S3 real trocando só as variáveis de ambiente.

```
cliente ──GET /v1/apps/{app}/manifest/{platform}──► api (Laravel for Rust)
                                                     │  escolhe a maior versão publicada
                                                     │  que aceita o build nativo do cliente
                                                     ▼
                                               artifactd ──► S3 (floci / AWS)
cliente ──GET /artifacts/{sha256}───────────────────►
```

O download do bundle nunca passa pela `api`: o manifesto entrega a URL do `artifactd` direto.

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
| Laravel for Rust | **0.2.0** (beta) | crate `laravel-rust`, com `database-sqlite` |
| Svelte | **5.60.2** | última do lock |
| Vite | **7.3.8** | a 8.4.1 é a última; segurada até validar o plugin `@sveltejs/vite-plugin-svelte` |
| Node / pnpm | **26.14.0** / **12.16.1** | LTS atual do Node |
| floci | `floci/floci` por **digest** | `latest` não é versão |
| Bases de build | `rust:1.100.1-slim` e `debian:stable-slim` por **digest** | rebuild reproduzível |

```sh
mise install          # rust, node, pnpm
docker compose build  # confere os digests
```

## Rodar

```sh
# A chave que assina o manifesto. Sem ela o compose se recusa a subir a api,
# porque um manifesto sem assinatura é recusado por todo cliente atualizado.
cd services/api && cargo run -- ota:key   # imprime OTA_SIGNING_KEY e a pública
cd ../.. && printf 'OTA_SIGNING_KEY=<valor acima>\n' >> .env

docker compose up -d --build
```

A build da `api` compila o framework do zero (cerca de 2 min); cada mudança de fonte invalida a
camada do `cargo build`. Para iterar, `cd services/api && cargo run -- serve` é mais rápido.

- artifactd: http://localhost:8090
- api: http://localhost:8080 (`/v1/...`) — Laravel for Rust
- admin: `cd services/admin && pnpm install && pnpm dev` → http://localhost:5173

O compose publica a API em **8080** no host (o container continua em 8000): a 8000 é bloqueada por
firewall nesta rede. Ajuste `OTA_ARTIFACTS_BASE` no `.env` da raiz para o IP que o aparelho alcança.

Para o aparelho, o `artifactd` precisa estar acessível no IP da máquina, não em `localhost`:

```sh
printf 'OTA_ARTIFACTS_BASE=http://192.168.0.10:8090\n' > .env
docker compose up -d api
```

## Acesso ao painel

Três formas de entrar, cada uma só aparece quando está configurada:

| Opção | Como habilitar | O que confere |
|---|---|---|
| **Muira** (OIDC) | `MUIRA_ISSUER`, `MUIRA_CLIENT_ID`, `MUIRA_CLIENT_SECRET` | id_token RS256 (JWKS, ignora chave `AKP`), nonce e allowlist |
| **Google / GitHub** | `GOOGLE_CLIENT_ID`/`GOOGLE_CLIENT_SECRET` ou `GITHUB_CLIENT_ID`/`GITHUB_CLIENT_SECRET` | e-mail verificado pelo provedor + allowlist |
| **Magic link** | `AUTH_MAGIC_ENABLED=true` e um transporte de e-mail (`MAIL_MAILER`) | link de uso único, 15 min, allowlist |

Todas dependem de `AUTH_ALLOWED_EMAILS` (lista separada por vírgula). **Allowlist vazia desliga** o
magic link e o login social: painel aberto é pior que painel fechado. O login cria uma sessão
opaca (hash no banco, 12 h), e o `Authorization: Bearer` do painel aceita essa sessão ou o
`OTA_ADMIN_TOKEN` estático (CI e scripts).

```http
GET  /v1/auth/options        → { token, magic, social: [...], muira }
POST /v1/auth/magic          { email }        → 204 sempre (não revela se o e-mail existe)
GET  /v1/auth/magic/{token}                   → 302 para o painel com a sessão
GET  /v1/auth/me                             → identidade da sessão
POST /v1/auth/logout                         → revoga a sessão
```

## Produção

- **CDN**: aponte `OTA_ARTIFACTS_BASE` para o host do CDN. O `artifactd` já responde
  `cache-control: immutable` e a URL é o sha256, então o cache pode ser permanente. O manifesto
  **não** deve ser cacheado (ou TTL de segundos): ele muda a cada publish.
- **Banco**: SQLite serve uma instância. Duas réplicas atrás de um balanceador precisam de
  `DATABASE_URL=postgres://…` (a feature `database-postgres` já está no `Cargo.toml`).
- **Segredos**: `OTA_SIGNING_KEY`, `OTA_ADMIN_TOKEN` e `OTA_ARTIFACTS_TOKEN` vêm do cofre do host,
  nunca do repositório. Rotação da chave: publique um build que confie nos dois `kid`s, troque
  `OTA_SIGNING_KEY_ID`, depois remova o antigo.
- **Retenção**: `api ota:gc --apply` num cron diário (dry-run é o padrão).
- **Health**: `GET /up`.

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

**Migração para Laravel for Rust** (o mesmo dia, com o app real):

- a `api` foi reescrita no framework em Rust; o mesmo app, com a mesma chave fixada no binário,
  aceitou um manifesto assinado pelo servidor novo (`1.7.0`, iOS e Android) e aplicou ao reabrir;
- o manifesto do servidor Rust foi verificado pelo **verificador TypeScript que roda no Hermes**:
  `{"ok":true}` — Rust assina, o cliente confere;
- `api` de pé em 8080 dentro do compose, com migrações rodando no start e a mesma chave pública.

Testes automatizados hoje: **18 Rust** (6 de unidade: payload, seed vs chave sodium, chave inválida,
comparação de versão, token constante; 6 de manifesto: assinatura verificada com `ed25519-dalek`,
adulteração, `204`, trava nativa, 404/422, chave pública; 6 de admin: 401, cadastro/duplicata, artefato
ausente, app desconhecido, plataforma não declarada, publicar/republicar/remover), **11 bun** (o
mesmo vetor assinado pelo servidor, adulteração, `kid`/`alg` desconhecido) e **2 Rust** no `artifactd`.

O fluxo anterior (cadastro, `minNative`, rollback por delete, artefato endereçado) segue coberto em
`docs/contract.md`.

## O que falta

- **auth com Muira**: o token único continua; falta decidir BFF vs SPA e registrar o client no
  console. O desenho e o que já está pronto estão em [`docs/auth.md`](docs/auth.md).
- **CDN**: configurar o host e o TTL do manifesto em produção (ver Produção).
- **retenção automática**: `ota:gc` existe, mas roda à mão; falta um cron no host.
- **autoria real**: `createdBy`/`publishedBy` são rótulos (`OTA_OPERATOR`); viram identidade quando
  o OIDC entrar.
- **pós-quântico**: Ed25519 hoje; `alg`/`kid` no manifesto deixam ML-DSA (iOS 26 / Android 17) entrar
  como rotação de chave, sem redesenho. O porquê está em `docs/contract.md`.

## Licença

MIT.
