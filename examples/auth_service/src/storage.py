import json
from pathlib import Path


# @scope.begin storage.normalize_key kind=fn
# @hash sha256:a0b809dc2fc5f913
# Ensure user_id contains only safe alphanumeric characters to prevent path traversal.
def normalize_key(user_id: str) -> str:
    cleaned = "".join(ch for ch in user_id if ch.isalnum() or ch in ("_", "-"))
    if not cleaned:
        raise ValueError("invalid user_id")
    return cleaned
# @scope.end storage.normalize_key


# @scope storage.load_profile
# @hash sha256:12a86e4e16d5e778
# @implements spec.storage sha256:c3cec3464439cf7f
# Load serialized user profile JSON from disk keyed by sanitized user ID.
def load_profile(base_dir: Path, user_id: str) -> dict:
    # @ref storage.normalize_key sha256:a0b809dc2fc5f913
    # Sanitize user_id before constructing filesystem path.
    safe_key = normalize_key(user_id)
    target = base_dir / f"{safe_key}.json"
    if not target.exists():
        return {"user_id": safe_key, "bio": ""}
    return json.loads(target.read_text(encoding="utf-8"))
