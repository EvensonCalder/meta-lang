from pathlib import Path

from auth import verify_token
from storage import load_profile


# @scope api.get_my_profile
# @hash sha256:e743a539c18f2caf
# @implements spec.platform sha256:6ee1daf042e13f09
# Authenticate request token and return the caller's profile record.
def get_my_profile(token: str, secret: str, data_dir: Path) -> dict:
    # @ref auth.verify_token sha256:2aeca1a670dee1ca
    # Enforce spec.auth requirement before accessing private user storage.
    user_id = verify_token(token, secret)

    # @ref default storage.load_profile sha256:12a86e4e16d5e778
    return load_profile(data_dir, user_id)
