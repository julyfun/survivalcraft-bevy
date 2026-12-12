import init, { build_terrain_mesh } from "./game.js";

let ready;
self.onmessage = async ({data}) => {
    if (data.module) {
        ready = init({module_or_path: data.module});
        return;
    }
    try {
        await ready;
        const mesh = build_terrain_mesh(data.request);
        postMessage({id: data.id, mesh}, mesh.flat(Infinity).filter(ArrayBuffer.isView).map(view => view.buffer));
    } catch (error) {
        postMessage({error: String(error)});
    }
};
