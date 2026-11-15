import jwt


# @scope auth.verify_token
# @hash sha256:2aeca1a670dee1ca
# @implements spec.auth sha256:9b28d374e1475558
# Purpose:
#   Validate an incoming bearer token and return verified subject claims.
# Design:
#   Centralizes JWT decoding and expiry verification so HTTP handlers remain decoupled from cryptographic details.
# Correctness:
#   Enforces HS256 algorithm allowlist and non-empty `sub` claim; raises ValueError on invalid or expired tokens.
def verify_token(token: str, secret: str) -> str:
    # @ref default pyjwt@2.9.0
    claims = jwt.decode(token, secret, algorithms=["HS256"])
    sub = claims.get("sub", "").strip()
    if not sub:
        raise ValueError("missing subject claim")
    return sub
