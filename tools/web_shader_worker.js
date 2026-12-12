import init, {preprocess_render_shader} from "./game.js";

let ready;
self.onmessage = async ({data}) => {
    if (data.module) {
        ready = init({module_or_path: data.module});
        ready.catch(error => postMessage({initError: String(error)}));
        return;
    }
    try {
        await ready;
        postMessage({id: data.id, result: preprocess_render_shader(data.sources, data.request)});
    } catch (error) {
        postMessage({id: data.id, error: String(error)});
    }
};
