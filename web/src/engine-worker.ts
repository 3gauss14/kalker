import init, { Context } from "../../kalk/pkg/kalk";

const channel = self as unknown as {
    onmessage: (event: MessageEvent<{ input: string; base: number }>) => void;
    postMessage: (message: object) => void;
};

async function start() {
    try {
        await init();
        const context = new Context();
        channel.onmessage = ({ data }: MessageEvent<{ input: string; base: number }>) => {
            try {
                const result = context.evaluate(data.input);
                let value: string | undefined;
                if (result) {
                    try {
                        if (!result.setRadix(data.base)) throw new Error("Invalid base.");
                        value = result.toPrettyString();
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
