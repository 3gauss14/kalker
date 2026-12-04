import init, { Context, helpText } from "../../kalk/pkg/kalk.js";

const channel = self as unknown as {
    onmessage: (event: MessageEvent<{ input: string; base: number }>) => void;
    postMessage: (message: object) => void;
};

async function start() {
    try {
        await init();
        const context = new Context();
        let explanation: string | undefined;
        channel.onmessage = ({ data }: MessageEvent<{ input: string; base: number }>) => {
            try {
                const query = /^(?::?help)(?:\s+([\s\S]*))?$/u.exec(data.input.trim());
                if (query) {
                    channel.postMessage({ type: "result", value: helpText(query[1] ?? "") });
                    return;
                }
                if (data.input.trim() === ":why") {
                    channel.postMessage({ type: "result", value: explanation ?? "No previous result." });
                    return;
                }
                const result = context.evaluate(data.input);
                let value: string | undefined;
                if (result) {
                    try {
                        if (!result.setRadix(data.base)) throw new Error("Invalid base.");
                        value = result.toPrettyString();
                        explanation = result.explanation();
                    } finally {
                        result.free();
                    }
                }
                channel.postMessage({ type: "result", value });
            } catch (error) {
                channel.postMessage({
                    type: "result",
                    error: error instanceof Error ? error.message : String(error),
                });
            }
        };
        channel.postMessage({ type: "ready" });
    } catch (error) {
        channel.postMessage({ type: "startup-error", error: String(error) });
    }
}
void start();
