"""Export structured Recipaedia & Bestiary data and English descriptions.

Reuses existing data/crafting-recipes24.json (referenced by index) and
data/creative24.json (for full item values). Pass --content-dir pointing at
an unpacked SC 2.5 Content.pak directory to export SC 2.5 stats/descriptions.
"""
import argparse
import json
import re
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

SKIP_CATEGORIES = {"Spawner Eggs", "Painted", "Dyed", "Fireworks", "Furniture", "User"}


def ftl_value(text: str) -> str:
    clean = " ".join(text.replace("\r", " ").replace("\n", " ").split())
    return "{ " + json.dumps(clean, ensure_ascii=False) + " }"


def slug(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")


def parse_float(raw: str, default: float = 0.0) -> float:
    raw = (raw or "").strip()
    if not raw:
        return default
    if raw.lower() == "infinity":
        return float("inf")
    try:
        return float(raw)
    except ValueError:
        return default


def resolve_float(raw: str):
    v = parse_float(raw, 0.0)
    if v == float("inf"):
        return "Infinity"
    return round(v, 3)


def parse_blocks_data(path: Path):
    lines = path.read_text(encoding="utf-8").splitlines()
    headers = lines[0].split(";")
    rows = {}
    for line in lines[2:]:
        if not line.strip():
            continue
        cols = line.split(";")
        row = {h: (cols[i] if i < len(cols) else "") for i, h in enumerate(headers)}
        cls = row.get("Class Name", "").strip()
        if cls:
            rows[cls] = row
    return rows


def export_recipaedia(content_dir: Path):
    creative = json.loads((ROOT / "data/creative24.json").read_text(encoding="utf-8"))
    recipes = json.loads((ROOT / "data/crafting-recipes24.json").read_text(encoding="utf-8"))["recipes"]
    blocks_rows = parse_blocks_data(content_dir / "BlocksData.txt")

    # Map CraftingId -> block row
    by_crafting = {}
    for cls, row in blocks_rows.items():
        cid = row.get("CraftingId", "").strip()
        if cid:
            by_crafting.setdefault(cid, row)
        base = cls[:-5].lower() if cls.endswith("Block") else cls.lower()
        by_crafting.setdefault(base, row)

    # Index recipes by full result value
    recipes_by_result = {}
    for idx, r in enumerate(recipes):
        recipes_by_result.setdefault(int(r["result"]), []).append(idx)

    # Preserve creative categories (excluding dynamic/generated categories with no unique recipes)
    categories = [c for c in creative["categories"] if c not in SKIP_CATEGORIES]
    cat_set = set(categories)

    seen_values = set()
    entries = []
    ftl_lines = []
    for e in creative["entries"]:
        cat = e["category"]
        val = int(e["value"])
        if cat not in cat_set or val in seen_values:
            continue
        seen_values.add(val)

        block_name = e["name"]
        row = by_crafting.get(slug(block_name).replace("-", ""))
        if row is None:
            for cid, r in by_crafting.items():
                dn = r.get("DefaultDisplayName", "").strip()
                if dn and dn.lower() == block_name.lower():
                    row = r
                    break
        props = {}
        desc = ""
        if row:
            desc = row.get("DefaultDescription", "").strip()
            for col, key in [
                ("MaxStacking", "stack"),
                ("DigResilience", "dig_resilience"),
                ("ExplosionResilience", "explosion_resilience"),
                ("FuelHeatLevel", "fuel_heat"),
                ("FuelFireDuration", "fuel_duration"),
                ("DefaultMeleePower", "melee_power"),
                ("DefaultProjectilePower", "projectile_power"),
                ("Durability", "durability"),
                ("DefaultNutritionalValue", "nutrition"),
                ("DefaultRotPeriod", "rot_period"),
            ]:
                raw = row.get(col, "").strip()
                if not raw:
                    continue
                if raw.lower() == "infinity":
                    props[key] = "Infinity"
                else:
                    try:
                        num = float(raw)
                        if num > 0 and num != -1:
                            props[key] = round(num, 3)
                    except ValueError:
                        pass

        desc_key = f"enc-b-{val}" if desc else ""
        if desc:
            ftl_lines.append(f"{desc_key} = {ftl_value(desc)}")

        r_indices = recipes_by_result.get(val, [])

        entries.append({
            "value": val,
            "category": cat,
            "name": block_name,
            "description_key": desc_key,
            "recipe_indices": r_indices,
            "props": props,
        })

    unique_descs = {}
    recipe_desc_keys = []
    for r in recipes:
        d = (r.get("description") or "").strip()
        if not d:
            recipe_desc_keys.append("")
            continue
        if d not in unique_descs:
            idx = len(unique_descs)
            key = f"enc-r-{idx}"
            unique_descs[d] = key
            ftl_lines.append(f"{key} = {ftl_value(d)}")
        recipe_desc_keys.append(unique_descs[d])

    return {
        "format": "RECIPAEDIA25/1",
        "categories": categories,
        "entries": entries,
        "recipe_desc_keys": recipe_desc_keys,
    }, ftl_lines


def resolve_template_components(el, by_guid):
    chain = []
    cur = el
    while cur is not None:
        chain.append(cur)
        parent = cur.attrib.get("InheritanceParent")
        cur = by_guid.get(parent) if parent else None
    comps = {}
    for c in reversed(chain):
        for ps in c.findall("ParameterSet"):
            if ps.attrib.get("Name") == "CreatureEggData":
                egg = comps.setdefault("CreatureEggData", {})
                for p in ps.findall("Parameter"):
                    egg[p.attrib["Name"]] = p.attrib.get("Value", "")
        for mc in c.findall("MemberComponentTemplate"):
            mname = mc.attrib.get("Name", "")
            d = comps.setdefault(mname, {})
            mcur = mc
            mchain = []
            while mcur is not None:
                mchain.append(mcur)
                mp = mcur.attrib.get("InheritanceParent")
                mcur = by_guid.get(mp) if mp else None
            for m in reversed(mchain):
                for p in m.findall("Parameter"):
                    d[p.attrib["Name"]] = p.attrib.get("Value", "")
                for ps in m.findall("ParameterSet"):
                    if ps.attrib.get("Name") == "Loot":
                        d["_Loot"] = [
                            p.attrib.get("Value", "")
                            for p in ps.findall("Parameter")
                        ]
    return comps


def export_bestiary(content_dir: Path):
    root = ET.parse(content_dir / "Database.xml").getroot()
    by_guid = {el.attrib["Guid"]: el for el in root.iter() if "Guid" in el.attrib}
    creative = json.loads((ROOT / "data/creative24.json").read_text(encoding="utf-8"))
    loot_data = json.loads((ROOT / "data/loot24.json").read_text(encoding="utf-8"))["profiles"]

    # Map block name/id -> value for loot display
    name_to_val = {}
    for e in creative["entries"]:
        name_to_val.setdefault(e["name"].lower(), int(e["value"]))
        name_to_val.setdefault(slug(e["name"]).replace("-", ""), int(e["value"]))

    seen_names = set()
    creatures = []
    ftl_lines = []
    for el in root.iter("EntityTemplate"):
        tname = el.attrib.get("Name", "")
        if not tname or tname.startswith("Abstract") or tname.endswith("_Saddled"):
            continue
        comps = resolve_template_components(el, by_guid)
        cr = comps.get("Creature") or comps.get("Player")
        if not cr:
            continue
        dn = cr.get("DisplayName", "").strip()
        desc = cr.get("Description", "").strip()
        if not dn or not desc or dn in seen_names:
            continue
        seen_names.add(dn)

        model_comp = None
        for k, v in comps.items():
            if k.endswith("Model") and ("ModelName" in v or "TextureOverride" in v):
                model_comp = v
                break
        model_name = (model_comp or {}).get("ModelName", "")
        tex_override = (model_comp or {}).get("TextureOverride", "")

        body = comps.get("Body", {})
        health = comps.get("Health", {})
        miner = comps.get("Miner", {})
        loco = comps.get("Locomotion", {})
        egg = comps.get("CreatureEggData", {})

        walk_speed = parse_float(loco.get("WalkSpeed", "0"))
        swim_speed = parse_float(loco.get("SwimSpeed", "0"))
        fly_speed = parse_float(loco.get("FlySpeed", "0"))
        speed = max(walk_speed, swim_speed, fly_speed)
        jump_speed = parse_float(loco.get("JumpSpeed", "0"))
        jump_height = round((jump_speed * jump_speed) / (2.0 * 10.0), 2) if jump_speed > 0 else 0.0
        resilience = parse_float(health.get("AttackResilience", "0"))
        attack_power = parse_float(miner.get("AttackPower", "0"))
        if tname == "FemalePlayer":
            attack_power *= 0.8
            resilience *= 0.8
            speed *= 1.03

        egg_idx = int(egg.get("EggTypeIndex", "-1")) if egg else -1
        order = egg_idx if egg_idx >= 0 else 2147483647

        # Resolve loot from existing loot24.json profile if present
        loot = []
        prof = loot_data.get(tname) or loot_data.get(tname.split("_")[0])
        if isinstance(prof, dict):
            for entry in prof.get("normal", []):
                val = int(entry.get("value", 0))
                if val > 0:
                    loot.append({
                        "value": val,
                        "min": int(entry.get("min", 1)),
                        "max": int(entry.get("max", 1)),
                        "probability": round(float(entry.get("probability", 1.0)), 3),
                    })

        cid = slug(tname)
        name_key = f"enc-cn-{cid}"
        desc_key = f"enc-c-{cid}"
        ftl_lines.append(f"{name_key} = {ftl_value(dn)}")
        ftl_lines.append(f"{desc_key} = {ftl_value(desc)}")

        creatures.append({
            "order": order,
            "id": cid,
            "template": tname,
            "name": dn,
            "name_key": name_key,
            "category": cr.get("Category", ""),
            "description_key": desc_key,
            "model": model_name,
            "texture": tex_override,
            "mass": resolve_float(body.get("Mass", "0")),
            "resilience": round(resilience, 3),
            "attack_power": round(attack_power, 3),
            "speed": round(speed, 2),
            "jump_height": jump_height,
            "is_herding": "HerdBehavior" in comps,
            "can_be_ridden": "Mount" in comps,
            "has_spawner_egg": egg.get("ShowEgg", "").lower() == "true",
            "loot": loot,
        })

    creatures.sort(key=lambda c: (c["order"], c["name"]))
    return {
        "format": "BESTIARY25/1",
        "creatures": creatures,
    }, ftl_lines


def write_or_check(path: Path, text: str, check: bool):
    if check:
        if not path.exists() or path.read_text(encoding="utf-8") != text:
            raise SystemExit(f"Stale generated file: {path}")
    else:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument(
        "--content-dir",
        type=Path,
        default=ROOT / "assets/imported",
        help="Directory containing BlocksData.txt and Database.xml",
    )
    p.add_argument("--check", action="store_true")
    args = p.parse_args()

    recipaedia, b_ftl = export_recipaedia(args.content_dir)
    bestiary, c_ftl = export_bestiary(args.content_dir)

    rec_text = json.dumps(recipaedia, ensure_ascii=False, indent=2) + "\n"
    bes_text = json.dumps(bestiary, ensure_ascii=False, indent=2) + "\n"
    ftl_text = (
        "# Generated encyclopedia descriptions. Run tools/export_encyclopedia.py.\n"
        + "\n".join(b_ftl + c_ftl)
        + "\n"
    )

    write_or_check(ROOT / "data/recipaedia.json", rec_text, args.check)
    write_or_check(ROOT / "data/bestiary.json", bes_text, args.check)
    write_or_check(ROOT / "assets/locales/en-US/encyclopedia.ftl", ftl_text, args.check)
    print(json.dumps({
        "categories": len(recipaedia["categories"]),
        "blocks": len(recipaedia["entries"]),
        "creatures": len(bestiary["creatures"]),
        "ftl_messages": len(b_ftl) + len(c_ftl),
    }))


if __name__ == "__main__":
    main()
