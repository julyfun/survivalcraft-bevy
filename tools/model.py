"""Convert Engine.Media.ModelData's rigid bone hierarchy into a glTF 2.0 GLB."""
import io
import json
import struct


def glb(data, read_string, texture=None):
    stream = io.BytesIO(data)
    stream.read(1)  # keepSourceVertexDataInTags
    def read(fmt):
        return struct.unpack("<" + fmt, stream.read(struct.calcsize("<" + fmt)))
    def count():
        value, = read("i")
        if not 0 <= value <= len(data):
            raise ValueError("Invalid ModelData count")
        return value

    nodes, roots, meshes, views, accessors = [], [], [], [], []
    binary = bytearray()
    def view(raw, target=None):
        binary.extend(b"\0" * (-len(binary) % 4))
        entry = dict(buffer=0, byteOffset=len(binary), byteLength=len(raw))
        if target:
            entry["target"] = target
        views.append(entry)
        binary.extend(raw)
        return len(views) - 1
    def accessor(buffer_view, component, length, shape, **kwargs):
        accessors.append(dict(bufferView=buffer_view, componentType=component,
                              count=length, type=shape, **kwargs))
        return len(accessors) - 1

    parents = []
    for _ in range(count()):
        parents.append(read("i")[0])
        nodes.append(dict(name=read_string(stream), matrix=read("16f")))
    for index, parent in enumerate(parents):
        if parent < 0:
            roots.append(index)
        else:
            nodes[parent].setdefault("children", []).append(index)
    parts = []
    for _ in range(count()):
        bone, = read("i")
        name = read_string(stream)
        num_parts = count()
        read("6f")
        local = []
        for _ in range(num_parts):
            local.append(read("3i"))
            read("6f")
        parts.append((bone, name, local))
    buffers = []
    sizes = [4, 8, 12, 16, 4, 4, 4, 4, 8, 8]
    for _ in range(count()):
        elements = []
        for _ in range(count()):
            offset, fmt = read("2i")
            elements.append((offset, fmt, read_string(stream)))
        stride = max(offset + sizes[fmt] for offset, fmt, _ in elements)
        vertices = stream.read(count())
        indices = stream.read(count())
        attrs, arrays = {}, {}
        names = {"POSITION": "POSITION", "NORMAL": "NORMAL", "TEXCOORD": "TEXCOORD_0"}
        for offset, fmt, semantic in elements:
            name = names.get(semantic.rstrip("0"))
            if not name:
                continue
            if fmt not in (1, 2):
                raise ValueError(f"Unexpected {semantic} format {fmt}")
            width = sizes[fmt]
            values = [vertices[i + offset:i + offset + width] for i in range(0, len(vertices), stride)]
            tuples = list(struct.iter_unpack("<" + "f" * (width // 4), b"".join(values)))
            bounds = dict(min=list(map(min, zip(*tuples))), max=list(map(max, zip(*tuples)))) if name == "POSITION" else {}
            attrs[name] = accessor(view(b"".join(values), 34962), 5126, len(values), f"VEC{width // 4}", **bounds)
            arrays[name] = tuples
        buffers.append((attrs, arrays, indices))
    if stream.tell() != len(data):
        raise ValueError("Trailing ModelData bytes")
    for bone, name, local in parts:
        prims = []
        for buf, start, size in local:
            attrs, arrays, index_bytes = buffers[buf]
            indices = list(struct.unpack_from(f"<{size}H", index_bytes, start * 2))
            # XNA model winding can be clockwise. Match glTF's front faces to source normals.
            if "NORMAL" in arrays:
                for n in range(0, len(indices), 3):
                    a, b, c = indices[n:n+3]
                    p, q, r = [arrays["POSITION"][i] for i in (a, b, c)]
                    u = [v-w for v,w in zip(q,p)]
                    v = [s-t for s,t in zip(r,p)]
                    cross = (u[1]*v[2]-u[2]*v[1], u[2]*v[0]-u[0]*v[2], u[0]*v[1]-u[1]*v[0])
                    if sum(s*t for s,t in zip(cross,arrays["NORMAL"][a])) < 0:
                        indices[n+1:n+3] = [c,b]
            idx = accessor(view(struct.pack(f"<{size}H", *indices), 34963), 5123, size, "SCALAR")
            prims.append(dict(attributes=attrs, indices=idx, material=0))
        nodes[bone].setdefault("children", []).append(len(nodes))
        nodes.append(dict(name=name+"Mesh", mesh=len(meshes)))
        meshes.append(dict(name=name, primitives=prims))
    material = dict(metallicFactor=0., roughnessFactor=1.)
    doc = dict(asset=dict(version="2.0"), scene=0, scenes=[dict(nodes=roots)], nodes=nodes,
               meshes=meshes, bufferViews=views, accessors=accessors, buffers=[dict(byteLength=len(binary))],
               materials=[dict(pbrMetallicRoughness=material, doubleSided=True, alphaMode="MASK")])
    if texture is not None:
        doc["images"] = [dict(bufferView=view(texture), mimeType="image/png")]
        doc["samplers"] = [dict(magFilter=9728,minFilter=9728)]
        doc["textures"] = [dict(source=0,sampler=0)]
        material["baseColorTexture"] = dict(index=0)
        doc["buffers"][0]["byteLength"] = len(binary)
    encoded = json.dumps(doc,separators=(",",":")).encode()
    encoded += b" " * (-len(encoded)%4)
    binary.extend(b"\0" * (-len(binary)%4))
    return (struct.pack("<4sII",b"glTF",2,28+len(encoded)+len(binary))
            + struct.pack("<I4s",len(encoded),b"JSON") + encoded
            + struct.pack("<I4s",len(binary),b"BIN\0") + binary)
