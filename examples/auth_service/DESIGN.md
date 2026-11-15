<!-- @scope.begin spec.platform kind=spec -->
<!-- @hash sha256:6ee1daf042e13f09 -->
# Auth & Profile Service Specification

Provides authenticated read/write access to private user profile records with strict bearer-token verification and atomic storage durability.
<!-- @scope.end spec.platform -->

<!-- @scope.begin spec.auth kind=spec -->
<!-- @hash sha256:9b28d374e1475558 -->
<!-- @parent spec.platform -->
## Authentication Contract
Every endpoint returning or mutating private user data must validate the caller's HMAC-SHA256 JWT signature and `exp` timestamp before touching storage.
<!-- @scope.end spec.auth -->

<!-- @scope.begin spec.storage kind=spec -->
<!-- @hash sha256:c3cec3464439cf7f -->
<!-- @parent spec.platform -->
## Storage Contract
Profile reads and writes are keyed by normalized `user_id` and isolate serialization details from HTTP handlers.
<!-- @scope.end spec.storage -->
