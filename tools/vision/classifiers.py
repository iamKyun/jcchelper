"""Verify and restore the two project-trained Vision classifiers.

The catalog reader uses only the standard library. Training dependencies are
imported only when rebuilding or checking a reviewed model.
"""
import hashlib
import io
import json
import re


# Match the native identity loader before reporting any candidate metrics.
IDENTITY_MODEL_BYTES = 2 * 1024**2
IDENTITY_SPEC_BYTES = 64 * 1024


def check_identity_size(path, limit=IDENTITY_MODEL_BYTES):
    if not path.is_file() or not 0 < path.stat().st_size <= limit:
        raise ValueError(f"{path.name} exceeds the desktop limit or is empty (1..{limit} bytes)")


# Keep the original single-CNN training baseline and frozen Vision attachments
# reproducible. The private .pt files are inputs only, never release artifacts.
FROZEN = {
    "identity.pt": "80618f91cd4096fa02ed6cb48a164ddcdaac96d891781036581e51c1f2394d57",
    "identity.json": "480fca4f72f3a01996e2d21cb26c3f51d1fcde69774827848a0a9dd86662a91c",
    "identity.onnx": "7ca5198c246767b1d9e19f8d5f5fbfa33c60ea29a7b58b31f964d2fe93ba2841",
    "source/identity.safetensors": "0ac8c620144cf908a681854a0176b0689bf5b9f489ed31c2a7bb3fbd88c59d33",
    "augments.pt": "862c426d73089b25300588fe046355732b257e5a866b801c83f769e5f0a74acd",
    "augments.json": "35f97d3a4cbb1a69d80bf928253564cf9afc652386bda8de80286a07a8448230",
    "augments.onnx": "bd429968bc647360e5a7cc160f76a59c4320afa853b77be4f2f1f052637ad0f6",
    "source/augments.safetensors": "28d62e75677291019ece44d799bc52aed7cce7386f0eaa42209237185d9cb2bf",
}

# The built-in classifier can abstain on a conflict with both supplemental
# networks. No primary prediction is relabelled. Review all four hashes together.
REVIEWED = {
    **FROZEN,
    "identity.pt": "9cf4512d945e1cc552090a1c7f82485ce069fcba60b47e8b5c43e2b9c945428f",
    "identity.json": "8bd125e92b59041effba8dc229106f85a404e0def3af176e4a3a74d829be3f35",
    "identity.onnx": "fe59b2b762c657d080d0b6692625855dd2626372c6682e150a21bb6f4ab40506",
    "source/identity.safetensors": "7cc029421bf58f6a2e1f1ff53fa4311f5b242266c99866fc2d30b935589bfdcf",
}
EXTRAS = frozenset(name for name in REVIEWED if not name.endswith(".pt"))


def sha(data):
    return hashlib.sha256(data).hexdigest()


def checked(name, data, *, builtin=False):
    """Training uses the frozen primary. A built-in release must opt into its own exact pins."""
    expected = REVIEWED if builtin else FROZEN
    if sha(data) != expected[name]:
        raise ValueError(f"Unreviewed classifier input: {name}")
    return data


def decode(data):
    def unique(pairs):
        obj = dict(pairs)
        if len(obj) != len(pairs):
            raise ValueError("Duplicate JSON field")
        return obj
    result = json.loads(data.decode("utf8"), object_pairs_hook=unique)
    if not isinstance(result, dict):
        raise ValueError("Expected a JSON object")
    return result


def check_labels(labels):
    if not isinstance(labels, list):
        raise ValueError("Expected an array of labels")
    for pair in labels:
        if not (isinstance(pair, list) and len(pair) == 2 and isinstance(pair[0], str)
                and re.fullmatch("[0-9]{1,12}", pair[0]) and isinstance(pair[1], str)
                and pair[1].strip()):
            raise ValueError("Invalid season label")
    if labels != sorted(labels) or len({key for key, _ in labels}) != len(labels):
        raise ValueError("Duplicate or unordered season labels")


def fingerprint(labels):
    """Same UTF-8 array of [string ID, name] pairs as the Rust reader."""
    check_labels(labels)
    return sha(json.dumps(labels, ensure_ascii=False, separators=(",", ":")).encode())


def check_specs(files, names):
    """Reject ambiguous output orders and a mismatched model, season or roster."""
    for kind in ("identity", "augments"):
        spec = decode(files[kind + ".json"])
        fields = {"format", "set", "threshold", "sha256"}
        fields |= {"roster", "ids"} if kind == "identity" else {"groups"}
        if (set(spec) != fields or type(spec["format"]) is not int or spec["format"] != 1
                or type(spec["set"]) is not int or spec["set"] != names["set"]
                or spec["sha256"] != sha(files[kind + ".onnx"])
                or not isinstance(spec["threshold"], (float, int))
                or not (.95 if kind == "identity" else .99) <= spec["threshold"] < 1):
            raise ValueError(f"Invalid {kind} model manifest")
        if kind == "identity":
            ids = spec["ids"]
            if (spec["roster"] != names["labels"] or not isinstance(ids, list)
                    or len(ids) < 2 or not all(isinstance(key, str) for key in ids)
                    or ids != sorted(set(ids))
                    or not set(ids) <= {key for key, _ in names["labels"]}):
                raise ValueError("Invalid identity classes")
        else:
            groups = spec["groups"]
            if not isinstance(groups, list) or not 2 <= len(groups) <= 1024 or not all(groups):
                raise ValueError("Invalid augment groups")
            for group in groups:
                check_labels(group)
            if groups != sorted(groups, key=lambda g: g[0]):
                raise ValueError("Invalid augment groups")
            return fingerprint(sorted(pair for group in groups for pair in group))


def restore(kind, weights, spec):
    """Restore only the expected architecture and tensor shapes, without pickle."""
    from safetensors.torch import load
    state = load(weights)
    if kind == "identity" and "base_mask" in state:
        from identity_supplement import restore_supplement
        net = restore_supplement(state, spec)
    elif kind == "identity":
        from train_identity import build
        net = build(len(spec["ids"]) + 1)
    elif kind == "augments":
        from train_augments import model
        net = model(len(spec["groups"]))
    else:
        raise ValueError("Unknown classifier")
    net.load_state_dict(state, strict=True)
    return net.eval()


def export(kind, net):
    """Recreate the reviewed ONNX bytes with the pinned PyTorch exporter."""
    import torch
    key, shape = ("rgb", (3, 48, 40)) if kind == "identity" else ("pixels", (3, 24, 24))
    buf = io.BytesIO()
    torch.onnx.export(net, torch.zeros(1, *shape), buf, input_names=[key],
                      output_names=["scores"], dynamic_axes={key: {0: "n"}, "scores": {0: "n"}},
                      opset_version=17, dynamo=False)
    return buf.getvalue()


def editable_model(kind, state, spec, graph):
    """Check an in-memory state against the exact runtime graph, including on trials."""
    import torch
    from safetensors.torch import save
    if not all(torch.is_tensor(t) and torch.isfinite(t).all() for t in state.values()):
        raise ValueError(f"Invalid {kind} tensor")
    editable = save({k: t.contiguous() for k, t in sorted(state.items())})
    restored = restore(kind, editable, spec)
    if any(t.dtype != state[k].dtype or not torch.equal(t, state[k]) for k, t in restored.state_dict().items()):
        raise ValueError(f"Editable {kind} weights changed")
    if export(kind, restored) != graph:
        raise ValueError(f"{kind} export differs from the ONNX file")
    return editable, restored


def verified_model(kind, folder):
    """Read three exact inputs, return only the allowed runtime files and tensors."""
    import numpy as np
    import onnx
    import onnxruntime as ort
    import torch

    def read(ext):
        name = kind + ext
        path = folder / name
        if not path.is_file() or path.stat().st_size > (IDENTITY_SPEC_BYTES if ext == ".json" else IDENTITY_MODEL_BYTES):
            raise ValueError(f"Missing or oversized classifier input: {name}")
        return checked(name, path.read_bytes(), builtin=True)

    raw, graph = read(".json"), read(".onnx")
    spec = decode(raw)
    torch.set_num_threads(2)
    state = torch.load(io.BytesIO(read(".pt")), map_location="cpu", weights_only=True)
    editable, restored = editable_model(kind, state, spec, graph)
    filename = f"source/{kind}.safetensors"
    checked(filename, editable, builtin=True)
    model = onnx.load_model_from_string(graph)
    onnx.checker.check_model(model)
    if (model.metadata_props or model.doc_string or model.graph.doc_string
            or any(t.external_data or t.doc_string for t in model.graph.initializer)
            or any(node.doc_string for node in model.graph.node)):
        raise ValueError(f"Unexpected metadata or external tensors in {kind}")
    options = ort.SessionOptions()
    options.intra_op_num_threads = options.inter_op_num_threads = 1
    run = ort.InferenceSession(graph, options, providers=["CPUExecutionProvider"])
    key, dims, classes = (("rgb", (3, 48, 40), len(spec["ids"])) if kind == "identity"
                          else ("pixels", (3, 24, 24), len(spec["groups"])))
    rng = np.random.default_rng(1902)
    for n in (1, 13):
        x = rng.uniform(-1 if kind == "identity" else 0, 1, (n, *dims)).astype(np.float32)
        actual, = run.run(None, {key: x})
        if actual.shape != (n, classes + 1) or not np.isfinite(actual).all():
            raise ValueError(f"Invalid {kind} output")
        with torch.inference_mode():
            expected = restored(torch.from_numpy(x)).numpy()
        np.testing.assert_allclose(actual, expected, rtol=1e-4, atol=1e-4, equal_nan=False)
    return {kind + ".json": raw, kind + ".onnx": graph, filename: editable}
