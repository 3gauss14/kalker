/** One persistent worker per calculator, discarded if it stops responding. */
export function createEngineClient(makeWorker, computationLimit = 5_000, startupLimit = 15_000) {
    let worker;
    let ready = false;
    let pending;
    let timer;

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
            () => reset("Calculation timed out. Calculator variables and functions were reset."),
            computationLimit
        );
        try {
            worker.postMessage(pending.request);
        } catch {
            reset("Could not start the calculation. Calculator variables and functions were reset.");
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
                reset(`Could not load the calculator: ${data.error}`);
            } else if (data.type === "result" && pending) {
                clearTimeout(timer);
                const active = pending;
                pending = undefined;
                if (data.error !== undefined) active.reject(new Error(data.error));
                else active.resolve(data.value);
            }
        };
        current.onerror = () => {
            if (worker === current) {
                reset("Calculator worker stopped. Calculator variables and functions were reset.");
            }
        };
        current.onmessageerror = current.onerror;
        timer = setTimeout(
            () => reset("Calculator startup timed out. Try running the calculation again."),
            startupLimit
        );
    }

    return {
        evaluate(input, base) {
            return new Promise((resolve, reject) => {
                if (pending) {
                    reject(new Error("A calculation is already running."));
                    return;
                }
                pending = { request: { input, base }, resolve, reject };
                try {
                    if (!worker) initialize();
                    else if (ready) dispatch();
                } catch {
                    reset("Could not start the calculator worker.");
                }
            });
        },
        cancel() {
            if (pending) reset("Calculation cancelled. Calculator variables and functions were reset.");
        },
        dispose() {
            reset("Calculator closed.");
        },
    };
}
