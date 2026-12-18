# Test-only signing keys (U-00c)

Generated on 2026-12-15 with the openssl CLI, for the fake Keycloak JWKS in the tests. They sign nothing
outside the tests and grant access to nothing; they are not secrets.

- `rsa2048.pem` (RS256/384/512), `rsa1024.pem` (the accepted difference: RSA keys under 2048 bits are rejected),
  `ec256.pem` (ES256, PKCS#8), `ec384.pem` (ES384, PKCS#8).
- `*.der`: the same private keys as DER (PKCS#1 for RSA, PKCS#8 for EC), which the tests load.
- `rsa1024-rs256.jwt`: an RS256 token signed with `rsa1024.pem` by the openssl CLI (aws-lc refuses to sign with a key under 2048 bits), valid for the tests' fixed clock (2026-12-14T12:00:00Z).
- `jwk-public.json`: the public JWK parameters of each key (`n`/`e`, or `crv`/`x`/`y`), derived with `openssl ... -text`.
