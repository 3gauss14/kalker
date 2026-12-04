import init, { Context, localizedHelpText } from "../../kalk/pkg/kalk.js";
import { normalizeLanguage, text } from "./language.mjs";
type Request = { input: string; base: number; language?: string };

const channel = self as unknown as {
    onmessage: (event: MessageEvent<Request>) => void;
    postMessage: (message: object) => void;
};

async function start() {
    try {
        await init();
        const context = new Context();
        let explanation: Record<string, string> | undefined;
        channel.onmessage = ({ data }: MessageEvent<Request>) => {
            try {
                const language = normalizeLanguage(data.language);
                const query = /^(?::?help)(?:\s+([\s\S]*))?$/u.exec(data.input.trim());
                if (query) {
                    channel.postMessage({ type: "result", value: localizedHelpText(query[1] ?? "", language) });
                    return;
                }
                if (data.input.trim() === ":why") {
                    channel.postMessage({ type: "result", value: explanation?.[language] ?? text(language, "No previous result.", "Предыдущего результата пока нет.") });
                    return;
                }
                const result = context.evaluateLocalized(data.input, language);
                let value: string | undefined;
                if (result) {
                    try {
                        if (!result.setRadix(data.base)) throw new Error(text(language, "Invalid base.", "Недопустимое основание системы счисления."));
                        value = result.toPrettyString();
                        explanation = { en: result.explanation(), ru: result.localizedExplanation("ru") };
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
