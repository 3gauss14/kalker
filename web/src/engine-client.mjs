import { text } from "./language.mjs";
/** One persistent worker per calculator, discarded if it stops responding. */
export function createEngineClient(makeWorker, computationLimit = 5_000, startupLimit = 15_000) {
    let worker;
    let ready = false;
    let pending;
    let timer;

    const localized = (en, ru) => text(pending?.request.language, en, ru);

    function reset(message) {
        clearTimeout(timer);
        const abandoned = worker;
        worker = undefined;
        ready = false;
        abandoned?.terminate();
        const active = pending;
        pending = undefined;
        if (active) active.reject(new Error(message));
    }

    function dispatch() {
        clearTimeout(timer);
        timer = setTimeout(
            () => reset(localized("Calculation timed out. Calculator variables and functions were reset.", "Превышено время вычисления. Переменные и функции сброшены.")),
            computationLimit
        );
        try {
            worker.postMessage(pending.request);
        } catch {
            reset(localized("Could not start the calculation. Calculator variables and functions were reset.", "Не удалось начать вычисление. Переменные и функции сброшены."));
        }
    }

    function initialize() {
        const current = makeWorker();
        worker = current;
        current.onmessage = ({ data }) => {
            if (worker !== current) return;
            if (data.type === "ready") {
                ready = true;
                if (pending) dispatch();
            } else if (data.type === "startup-error") {
                reset(`${localized("Could not load the calculator", "Не удалось загрузить калькулятор")}: ${data.error}`);
            } else if (data.type === "result" && pending) {
                clearTimeout(timer);
                const active = pending;
                pending = undefined;
                if (data.error !== undefined) active.reject(new Error(data.error));
                else active.resolve(data.math ?? data.value);
            }
        };
        current.onerror = () => {
            if (worker === current) {
                reset(localized("Calculator worker stopped. Calculator variables and functions were reset.", "Процесс вычисления остановился. Переменные и функции сброшены."));
            }
        };
        current.onmessageerror = current.onerror;
        timer = setTimeout(
            () => reset(localized("Calculator startup timed out. Try running the calculation again.", "Калькулятор не успел запуститься. Попробуй вычислить ещё раз.")),
            startupLimit
        );
    }

    return {
        evaluate(input, base, language, angleUnit) {
            return new Promise((resolve, reject) => {
                if (pending) {
                    reject(new Error(text(language, "A calculation is already running.", "Вычисление уже выполняется.")));
                    return;
                }
                pending = { request: { input, base, ...(language ? {language} : {}), ...(angleUnit ? {angleUnit} : {}) }, resolve, reject };
                try {
                    if (!worker) initialize();
                    else if (ready) dispatch();
                } catch {
                    reset(localized("Could not start the calculator worker.", "Не удалось запустить процесс вычисления."));
                }
            });
        },
        cancel() {
            if (pending) reset(localized("Calculation cancelled. Calculator variables and functions were reset.", "Вычисление отменено. Переменные и функции сброшены."));
        },
        dispose() {
            reset(localized("Calculator closed.", "Калькулятор закрыт."));
        },
    };
}
