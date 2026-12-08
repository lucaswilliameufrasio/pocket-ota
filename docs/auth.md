# Autenticação do painel

> **Muira é opcional.** O mecanismo atual é o token único e ele continua funcionando; nenhum código,
> endpoint ou variável de ambiente depende de OIDC. Este documento só registra a opção para quando
> você quiser identidade por operador, e o que ela exigiria.

## Hoje

A superfície de operador aceita um **token único** (`OTA_ADMIN_TOKEN`), comparado em tempo
constante. Todo mundo que tem o token é a mesma pessoa: o `OTA_OPERATOR` gravado em `createdBy` e
`publishedBy` é um rótulo, não uma identidade. Para um operador só isso é aceitável; para dois, não.

## Opção: Muira (não obrigatória)

[Muira](https://auth.lucaswilliameufrasio.com), o OIDC do próprio parque. O contrato relevante:

- `access_token` é JWT **RS256**, `iss` = issuer, `aud` = `client_id`, `exp` 1 h;
- `sub` é o id estável do usuário (UUID v7) — a chave é o `sub`, nunca o e-mail;
- `amr` traz `"mfa"` quando houve segundo fator; `auth_time` diz quando;
- o `id_token` pode ser **ML-DSA-44** por client; o JWKS publica a chave como `kty: "AKP"`.
  O validador precisa **ignorar chave que não sabe usar** (RFC 7517 §5) em vez de derrubar o
  conjunto, e escolher o algoritmo pela chave do `kid`, nunca pelo header do token;
- endpoints só os do discovery (`/.well-known/openid-configuration`, `/oauth/jwks.json`,
  `/oauth/token`, `/oauth/revoke`).

## Se e quando adotar (decisão sua)

O painel é uma SPA Svelte servida estática. Para usar Muira há dois caminhos:

1. **BFF (recomendado)**: uma camada de servidor na frente do SPA guarda o segredo, troca o código
   e mantém a sessão em cookie `HttpOnly`; o navegador nunca vê token. Custa um processo a mais.
2. **SPA com PKCE**: o navegador faz o fluxo e guarda o access token em memória. É o último recurso
   do guia: refresh rotativo com revogação de família precisa de um escritor único, e duas abas
   renovando juntas derrubam a sessão.

Nos dois casos é preciso **registrar o client** no console do Muira (Aplicações), com as redirect
URIs exatas de dev e produção, e guardar o `client_secret` só no servidor. Sem esse registro não
existe token para validar — por isso a implementação não foi feita ainda: seria código morto e sem
teste de ponta a ponta.

## Implementado

- sessão opaca de 12 h (hash no SQLite), aceita no lugar do token estático;
- **magic link** próprio: token de uso único (15 min), só para e-mail na allowlist, enviado pelo
  transporte configurado;
- **Google/GitHub** pelo login social do framework, com e-mail verificado + allowlist;
- **Muira** OIDC: authorization code + PKCE, state/nonce na sessão, id_token RS256 validado por
  JWKS (chave `AKP` ignorada), allowlist.
- `GET /v1/auth/options` diz ao painel o que mostrar; sem configuração, o botão não aparece.

Testes: magic link (pedido, uso único, replay, expiração), sessão (autoriza, expira, logout),
social com `social::fake` (permitido, estranho, e-mail não verificado).

- a `api` aceita `OTA_ADMIN_TOKEN` **ou** um validador OIDC, sem mudar os handlers: o middleware
  `require_admin` é o único ponto que decide;
- a autoria já grava `createdBy`/`publishedBy`; quando o `sub` chegar, o rótulo vira identidade sem
  migração de dados (a coluna é texto);
- os testes de admin usam `token(...)`, então trocar o middleware não reescreve a suíte.

## Enquanto isso

- o token de dev (`dev-admin-token`) está no compose e não vale fora da máquina local;
- em produção, `OTA_ADMIN_TOKEN` deve ser um segredo de 32+ bytes, rotacionável sem deploy;
- áreas sensíveis (publicar, remover) podem exigir `acr_values=mfa` no dia em que o login existir.
