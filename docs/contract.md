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
  "version": "1.2.0",
  "sha256": "85cb601737899fe351b80464c017731175a79d2d1833006443874abf523f90fd",
  "size": 8888,
  "url": "http://10.99.99.134:8090/artifacts/85cb6017….hbc",
  "mandatory": false,
  "minNative": 7,
  "notes": "corrige o giro travado",
  "publishedAt": "2026-12-06T22:36:46Z"
}
```

O app deve: baixar `url`, conferir `sha256` e `size`, gravar de forma atômica e aplicar no próximo
launch (ou pedir para o usuário reabrir). Se `mandatory` for `true`, a UI deve insistir.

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

## Publicar release (admin)

O binário vai **antes** para o `artifactd`:

```http
POST /artifacts            (artifactd, multipart, campo `file`)
→ { "sha256": "85cb60…", "size": 8888, "key": "bundles/85cb60….hbc" }
```

Depois o registro no Laravel:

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
- a chave primária lógica é `(app, platform, channel, version)`; republicar a mesma versão atualiza.

### Remover (rollback)

```http
DELETE /v1/releases/{id}
```

Como o manifesto resolve a maior versão publicada, apagar a release ruim devolve os clientes à
anterior. Não existe "rollback para a 1.0.0" explícito: o histórico é a própria lista.

## Artefato (artifactd)

```http
POST /artifacts                      multipart, campo `file`
GET  /artifacts/{sha256}             bytes + `cache-control: immutable`
GET  /health
```

Conteúdo endereçado: a chave no S3 é `bundles/{sha256}.hbc`. Dois uploads com os mesmos bytes não
duplicam nada, e o `sha256` do manifesto é a própria chave — o cliente confere o que baixou.

## Garantias e limites

- **Nunca** transita código nativo. Um bundle que espere um binário novo deve ser publicado com
  `minNative` maior, e o servidor então o esconde de quem não atualizou.
- O manifesto é servido sem credencial: não coloque nada sensível nele.
- Sem assinatura de manifesto ainda: a confiança é HTTPS + sha256 do artefato. Assinar (Ed25519)
  fecha a cadeia contra host comprometido.
- `204` vs `200` importa: um cliente que trate `204` como erro vai baixar bundle a cada abertura.
