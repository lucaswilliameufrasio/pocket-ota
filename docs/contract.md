# Contrato

Duas superfícies: uma que o **app** consome (pública, sem credencial) e uma que o **operador** usa
(token de admin). Tudo em JSON.

## Manifest (o app consome)

```http
GET /v1/apps/{app}/manifest/{platform}?channel=stable&native=7&version=1.1.0
```

| Query | Obrigatório | Uso |
|---|---|---|
| `native` | recomendado | build nativo do app (`CFBundleVersion` / `versionCode`) |
| `version` | recomendado | versão OTA que o app já tem instalada |
| `channel` | não | default `stable` |

Respostas:

| Status | Quando |
|---|---|
| `200` | há versão maior que a do app, compatível com o build nativo |
| `204` | o app já está na versão corrente (ou não há release no canal) |
| `404` | app não cadastrado, ou plataforma não declarada para ele |
| `422` | canal não declarado para o app (a resposta lista os canais válidos) |

```json
{
  "app": "roleta",
  "platform": "ios",
  "channel": "stable",
  "version": "1.2.0",
  "sha256": "85cb601737899fe351b80464c017731175a79d2d1833006443874abf523f90fd",
  "size": 8888,
  "minNative": 7,
  "mandatory": false,
  "notes": "corrige o giro travado",
  "publishedAt": "2026-12-06T22:36:46Z",
  "url": "http://10.99.99.134:8090/artifacts/85cb6017….hbc",
  "signature": {
    "alg": "ed25519",
    "kid": "k1",
    "value": "KSUV6C9JNNX8cCMXrNwVzXIJMErTG0VqMEmFw4V+c3pfBo091lZ8UzMzcOdTdfPho0MJwXCDo+n1t0RpIlr0Dw=="
  }
}
```

O app deve: **conferir a assinatura antes de qualquer coisa**, comparar `app`/`platform`/`channel` com
sua própria configuração, baixar `url`, conferir `sha256` e `size`, gravar de forma atômica e aplicar
no próximo launch (ou pedir para o usuário reabrir). Se `mandatory` for `true`, a UI deve insistir.

Um manifesto sem `signature`, com `kid` desconhecido ou cuja assinatura não feche é **recusado**: o
app não aplica e trata como "sem atualização", não como sucesso.

### Assinatura do manifesto

Ed25519 (libsodium no servidor). O segredo nunca sai do servidor; a chave pública fica embutida no
app, distribuída por `GET /v1/signing-key`:

```http
GET /v1/signing-key
200 { "kid": "k1", "alg": "ed25519", "publicKey": "uXpRNE80MnxI+1WhV33vIX1NsDH96xlIFrspTAyuXNg=" }
```

O payload assinado é texto, uma linha por campo, na ordem abaixo. Texto livre (`notes`) entra como
SHA-256 porque regras de escape são o que mais diverge entre linguagens:

```
pocket-ota/1
app=roleta
platform=ios
channel=stable
version=1.2.0
sha256=85cb6017…
size=8888
minNative=7
mandatory=0
notes=<sha256 hex de notes>
publishedAt=2026-12-06T22:36:46Z
```

com `\n` entre as linhas e um `\n` final. `url` **não** é assinada: CDN pode mudar de host, e o
conteúdo continua preso ao `sha256` assinado.

Rotação: o `kid` viaja no manifesto. Publique um build que confie nos dois ids, troque
`OTA_SIGNING_KEY`/`OTA_SIGNING_KEY_ID` no servidor, e só então remova o id velho do app.

Sem `OTA_SIGNING_KEY` o servidor responde `503` em vez de servir um manifesto que nenhum cliente
atualizado aceitaria.

`404` não é "sem atualização": é app mal configurado. Trate como erro de integração, não como sucesso.

## Cadastro de apps (admin)

Sem app cadastrado não existe publicação. É o que impede um slug digitado errado de virar um app
fantasma cujo manifesto ninguém lê.

```http
GET  /v1/apps
POST /v1/apps
Authorization: Bearer <token>
Content-Type: application/json

{ "slug": "roleta", "name": "Roleta de Bar",
  "platforms": ["ios", "android"], "channels": ["stable", "beta"] }
```

`201` devolve o app criado. `422` traz os erros por campo (`errors.slug`, `errors.platforms`, …).
O app guarda `createdBy` (o `OTA_OPERATOR` configurado) — um rótulo de quem operou, não uma
identidade: o token continua sendo a única credencial.

## Adoção (app → servidor)

O app reporta um lançamento; o servidor conta. **Nenhum identificador viaja**: a linha é
`app/platform/version/native/dia` com um contador, então a resposta é "quantos lançamentos na 1.7.0
hoje" sem guardar nada que identifique um aparelho.

```http
POST /v1/apps/{app}/telemetry        (público, sem credencial)
Content-Type: application/json

{ "platform": "ios", "version": "1.7.0", "native": 2 }
→ 204
```

App, plataforma ou versão não publicada também respondem `204`: telemetria é *fire-and-forget*, e um
`404` só ensinaria a quem sonda quais slugs existem. A versão precisa constar no histórico de
publicações daquele app e plataforma — mantido mesmo depois de um rollback, para que aparelhos
que ficaram na versão removida continuem contando, com três segmentos numéricos de até 10 dígitos; `native` vai até
`2147483647`, a faixa da coluna. Payloads fora disso respondem `422` e não gravam nada.

Leitura (admin), agregada por plataforma/versão:

```http
GET /v1/apps/{app}/adoption
Authorization: Bearer <token>

200 { "data": { "launches": 4, "versions": [
  { "platform": "ios", "version": "1.6.0", "hits": 1 },
  { "platform": "ios", "version": "1.7.0", "hits": 3 }
] } }
```

## Publicar release (admin)

O binário vai **antes** para o `artifactd`:

```http
POST /artifacts            (artifactd, multipart, campo `file`, Bearer token)
→ { "sha256": "85cb60…", "size": 8888, "key": "bundles/85cb60….hbc" }
```

Depois o registro na `api`:

```http
POST /v1/releases
Authorization: Bearer <token>

{ "app": "roleta", "platform": "ios", "channel": "stable",
  "version": "1.2.0", "minNative": 7,
  "sha256": "85cb60…", "size": 8888,
  "notes": "…", "mandatory": false }
```

Regras aplicadas pelo servidor:

- `app` precisa existir no registro;
- `platform` precisa estar em `apps.platforms`;
- `channel` precisa estar em `apps.channels`;
- `version` é semver `x.y.z`;
- o artefato precisa existir no `artifactd` (HEAD antes de gravar, senão `422`);
- a chave primária lógica é `(app, platform, channel, version)`; republicar a mesma versão atualiza
  e regrava `publishedBy` (o `OTA_OPERATOR` daquele publish).

### Remover (rollback)

```http
DELETE /v1/releases/{id}
```

Como o manifesto resolve a maior versão publicada, apagar a release ruim devolve os clientes à
anterior. Não existe "rollback para a 1.0.0" explícito: o histórico é a própria lista.

## Artefato (artifactd)

```http
POST   /artifacts            multipart, campo `file`, Bearer token
GET    /artifacts            lista (Bearer token): sha256, size, lastModified
GET    /artifacts/{sha256}   bytes + `cache-control: immutable` (público)
DELETE /artifacts/{sha256}   Bearer token; 204, ou 404 se não existe
GET    /health
```

Conteúdo endereçado: a chave no S3 é `bundles/{sha256}.hbc`. Dois uploads com os mesmos bytes não
duplicam nada, e o `sha256` do manifesto é a própria chave — o cliente confere o que baixou.

O `GET` **recalcula** o sha256 do objeto antes de responder. Objeto corrompido ou trocado no storage
vira `502` no read, em vez de chegar truncado no aparelho. Artefato inexistente é `404` (é o caso
normal de uma versão antiga já coletada), não `502`.

### Retenção

`php artisan ota:gc` lista os artefatos e apaga os que nenhuma release referencia, com carência de
30 dias (`--days`). Dry-run por padrão; `--apply` apaga. A carência existe porque *deletar a release
é o rollback*: o bundle precisa sobreviver tempo suficiente para uma republicação.

## Segurança

| Ameaça | Defesa |
|---|---|
| host/CDN comprometido servindo outro bundle | assinatura Ed25519 verificada no app |
| manifesto de outro app com a mesma chave | `app`/`platform`/`channel` na assinatura + conferência local |
| objeto corrompido ou truncado no storage | sha256 recalculado no read do `artifactd` |
| upload/delete anônimo | Bearer token no `artifactd` (fail closed sem token) |
| upload de artefato que não existe na API | `HEAD` no publish antes de gravar a release |
| pull de bundle para binário antigo | `minNative` |

### Pós-quântico

A assinatura é Ed25519 hoje, e a decisão de **não** usar ML-DSA agora é consciente:

- o ataque quântico relevante para OTA é **falsificação de assinatura**, e ele exige um computador
  quântico tolerante a falhas que não existe. O risco de curto prazo é host comprometido, e Ed25519
  cobre isso;
- ML-DSA (FIPS 204) só está disponível de fábrica em iOS 26 (CryptoKit, ML-DSA-65/87) e Android 17
  (Keystore). Um app que precise rodar em iOS 18/Android 14 não tem verificação nativa, e uma
  implementação em JS seria justamente o tipo de código que não se escreve à mão;
- o custo de migrar depois é de **rotação de chave**, não de redesenho: `alg` e `kid` já estão no
  manifesto, e o `kid` permite que um build novo confie na chave velha e na nova ao mesmo tempo.

Quando a base mínima suportar, o caminho é publicar `alg: "ml-dsa-65"` (sozinho ou híbrido com
Ed25519) e um app que aceite os dois. Cliente que não conhece o `alg` recusa, que é o comportamento
correto — por isso a troca começa por um build, nunca por um manifesto.

## Garantias e limites

- **Nunca** transita código nativo. Um bundle que espere um binário novo deve ser publicado com
  `minNative` maior, e o servidor então o esconde de quem não atualizou.
- O manifesto é servido sem credencial: não coloque nada sensível nele.
- Sem assinatura de manifesto ainda: a confiança é HTTPS + sha256 do artefato. Assinar (Ed25519)
  fecha a cadeia contra host comprometido.
- `204` vs `200` importa: um cliente que trate `204` como erro vai baixar bundle a cada abertura.
