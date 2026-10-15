#!/usr/bin/env python3
"""Inspeciona um login em memória; imprime somente metadados categóricos, sem tokens."""
import argparse
import base64
from collections import OrderedDict
from datetime import UTC, datetime
import json
from pathlib import Path
import socket
import struct
import time
import tomllib

from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, utils

from compatibility_capture import InvalidPacket, Observer, inflate, ipv4_udp, require

# Chave pública histórica; não é segredo nem autoridade Microsoft atual.
HISTORICAL_ROOT = "MHYwEAYHKoZIzj0CAQYFK4EEACIDYgAE8ELkixyLcwlZryUQcu1TvPOmI2B7vX83ndnWRUaXm74wFfa5f/lwQNTfrLVHa2PmenpGI6JhIMUJaWZrjmMj90NoKNFSNBuKdm8rYiXsfaz3K36x/1U26HpG0ZxK/V1V"


def public_key(value):
    require(isinstance(value, str) and len(value) <= 512)
    key = serialization.load_der_public_key(base64.b64decode(value, validate=True))
    require(isinstance(key, ec.EllipticCurvePublicKey) and isinstance(key.curve, ec.SECP384R1))
    return key


def token_parts(token):
    require(isinstance(token, str) and len(token) <= 65536)
    parts = token.split(".")
    require(len(parts) == 3 and all(parts) and len(parts[0]) <= 2048)
    decoded = [base64.b64decode(part + "=" * (-len(part) % 4), altchars=b"-_", validate=True) for part in parts]
    header, claims = json.loads(decoded[0]), json.loads(decoded[1])
    require(isinstance(header, dict) and isinstance(claims, dict))
    return header, claims, decoded[2], (parts[0] + "." + parts[1]).encode("ascii")


def signature_valid(parts, key):
    try:
        header, _, signature, signed = parts
        require(header.get("alg") == "ES384" and not header.get("crit") and len(signature) == 96)
        der = utils.encode_dss_signature(int.from_bytes(signature[:48]), int.from_bytes(signature[48:]))
        key.verify(der, signed, ec.ECDSA(hashes.SHA384()))
        return True
    except Exception:
        return False


def time_status(claims, now, skew):
    """Classifica sem divulgar timestamps dos claims; limites iguais ao verificador Rust."""
    if "nbf" not in claims and "exp" not in claims:
        return "absent"
    if "nbf" not in claims or "exp" not in claims:
        return "incomplete"
    nbf, exp = claims["nbf"], claims["exp"]
    if any(type(value) is not int or not 0 <= value <= 2**64 - 1 for value in (nbf, exp)):
        return "invalid_type"
    if exp <= nbf:
        return "invalid_interval"
    if nbf > min(2**64 - 1, now + skew):
        return "not_yet_valid"
    if min(2**64 - 1, exp + skew) <= now:
        return "expired"
    return "valid"


def token_summary(token, roots, now, skew=30):
    row = {"parseable": False}
    try:
        parts = token_parts(token)
        header, claims, signature, _ = parts
        row.update(parseable=True, algorithm_es384=header.get("alg") == "ES384", signature_96_bytes=len(signature) == 96,
                   nbf_present="nbf" in claims, exp_present="exp" in claims,
                   identity_key_present=isinstance(claims.get("identityPublicKey"), str),
                   extra_data_present=isinstance(claims.get("extraData"), dict))
        row["time_status"] = time_status(claims, now, skew)
        row["valid_time_window"] = row["time_status"] == "valid"
        row["trusted_root_signature_valid"] = any(signature_valid(parts, root) for root in roots)
        try:
            row["declared_key_signature_valid"] = signature_valid(parts, public_key(header.get("x5u")))
        except Exception:
            row["declared_key_signature_valid"] = False
        return row, parts
    except Exception:
        return row, None


def diagnose_login(packet, roots, now, skew=30, mode="trusted"):
    require(len(packet) >= 9 and packet[0] == 1)
    protocol, size = struct.unpack_from(">II", packet, 1)
    require(size == len(packet) - 9)
    raw = inflate(packet[9:])
    require(len(raw) >= 8)
    chain_size = struct.unpack_from("<I", raw)[0]
    require(0 < chain_size <= 65536 and 4 + chain_size + 4 <= len(raw))
    chain = json.loads(raw[4:4 + chain_size])
    require(isinstance(chain, dict) and isinstance(chain.get("chain"), list) and 1 <= len(chain["chain"]) <= 4)
    offset = 4 + chain_size
    skin_size = struct.unpack_from("<I", raw, offset)[0]
    require(0 < skin_size <= 65536 and offset + 4 + skin_size == len(raw))
    summaries, keys = [], []
    for token in chain["chain"]:
        summary, parts = token_summary(token, roots, now, skew)
        summaries.append(summary)
        if parts:
            try:
                keys.append(public_key(parts[1].get("identityPublicKey")))
            except Exception:
                pass
    skin, skin_parts = token_summary(raw[offset + 4:].decode("utf-8"), roots, now, skew)
    skin["signature_matches_chain_key"] = skin_parts is not None and any(signature_valid(skin_parts, key) for key in keys)
    return {"diagnostic": "login_metadata_v2", "observed_at_utc": datetime.fromtimestamp(now, UTC).isoformat(),
            "clock_skew_seconds": skew, "configured_authentication_mode": mode,
            "chain_expiration_required": mode != "legacy_local", "protocol_84": protocol == 84, "chain_tokens": summaries, "skin_token": skin,
            "notice": "Metadados não autenticam uma conta nem aprovam entrada no mundo; tokens/identidade/skin não são gravados."}


class LoginObserver(Observer):
    def __init__(self, roots, skew=30, mode="trusted"):
        super().__init__()
        self.roots = roots
        self.skew = skew
        self.mode = mode
        self.result = None

    def application(self, packet, nested=False):
        if packet and packet[0] == 1:
            self.result = diagnose_login(packet, self.roots, int(time.time()), self.skew, self.mode)
            return []
        return super().application(packet, nested)


def udp_payload(packet, port):
    """AF_PACKET/SOCK_DGRAM começa no cabeçalho IPv4, sem Ethernet."""
    result = ipv4_udp(packet, port)
    return (result[1], result[2]) if result is not None and result[0] == "client" else None


def diagnostic_policy(config):
    """Lê somente política pública, incluindo configuração local sem raízes confiáveis."""
    auth = config.get("authentication", {})
    require(isinstance(auth, dict))
    mode = auth.get("mode", "trusted")
    require(mode in ("trusted", "self_signed", "legacy_local"))
    root_texts = auth.get("trusted_keys", [HISTORICAL_ROOT])
    require(isinstance(root_texts, list) and len(root_texts) <= 4)
    require(mode != "trusted" or len(root_texts) > 0)
    roots = [public_key(value) for value in root_texts]
    skew = auth.get("clock_skew_seconds", 30)
    require(type(skew) is int and 0 <= skew <= 120)
    return roots, skew, mode


def capture(args):
    config = tomllib.loads(args.config.read_text()) if args.config else {}
    roots, skew, mode = diagnostic_policy(config)
    observers = OrderedDict()
    deadline = time.monotonic() + args.duration
    with socket.socket(socket.AF_PACKET, socket.SOCK_DGRAM, socket.htons(0x0800)) as incoming:
        incoming.bind((args.interface, 0))
        incoming.settimeout(1)
        print("Aguardando uma tentativa de login; nada será gravado em disco...", flush=True)
        while time.monotonic() < deadline:
            try:
                packet = incoming.recv(65535)
            except socket.timeout:
                continue
            result = udp_payload(packet, args.port)
            if result is None:
                continue
            peer, payload = result
            if peer not in observers:
                if len(observers) >= 4:
                    observers.popitem(last=False)
                observers[peer] = LoginObserver(roots, skew, mode)
            observer = observers[peer]
            try:
                observer.observe("client", payload, time.monotonic())
            except (InvalidPacket, ValueError, KeyError, TypeError, struct.error, UnicodeError):
                continue
            if observer.result is not None:
                print(json.dumps(observer.result, ensure_ascii=False, indent=2), flush=True)
                return
    raise SystemExit("Prazo encerrado sem login decodificável; nenhum conteúdo foi salvo.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--interface", default="eth0")
    parser.add_argument("--port", type=int, default=19132)
    parser.add_argument("--duration", type=int, default=120)
    parser.add_argument("--config", type=Path)
    args = parser.parse_args()
    if not 1 <= args.port <= 65535 or not 1 <= args.duration <= 300:
        parser.error("Porta ou duração fora do limite.")
    capture(args)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        pass
    except Exception:
        raise SystemExit("Diagnóstico não concluído: confira configuração, dependências e acesso à rede do container.") from None
