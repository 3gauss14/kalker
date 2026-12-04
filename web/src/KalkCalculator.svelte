<svelte:options tag="kalk-calculator" />

<script lang="ts">
    import { onDestroy, onMount, tick } from "svelte";
    import "./ConsoleLine.svelte";
    import { baseCommand, tokenize } from "./repl-input.mjs";
    import { normalizeLanguage, text } from "./language.mjs";
    import { exportPreferences, importPreferences } from "./shared-settings.mjs";
    import { copyPayload } from "./math-copy.mjs";
    import { createEngineClient } from "./engine-client.mjs";

    const engine = createEngineClient(
        () => new Worker(new URL("./engine-worker.ts", import.meta.url), { type: "module" })
    );

    // Props, HTML doesn't recognise them if they're not like this
    export let identifiercolor = "cornflowerblue";
    export let operatorcolor = "darkorange";
    export let promptcolor = "mediumseagreen";
    export let errorcolor = "tomato";
    export let linkcolor = "cornflowerblue";
    export let hinttext = "";
    export let autofocus = false;
    export let buttonpanel = false;
    export let numberrow = false;

    type MathResult = { kind: "math"; value: string; exact?: string; status: "exact" | "approximate" | "unknown" };
    type OutputLine = { status?: MathResult["status"]; text: string; kind: "input" | "result" | "error" | "help" };
    let outputLines: OutputLine[] = [];
    let history: string[] = [];
    let draft = "";
    let buttonRowValues = [
        "+",
        "-",
        "×",
        "÷",
        "^",
        "=",
        ".",
        "(",
        "√",
        "π",
        ",",
        "%",
        "∑",
        "⌊",
        "⌈",
        "∫",
    ];
    let numberRowValues = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
    let outputElement: HTMLElement;
    let selectedLineOffset: number = 0;
    let inputElement: HTMLTextAreaElement;
    let inputText = "";
    let currentBase = 10;
    let language = "en";
    let angleUnit = "rad";
    let theme = "system";
    let copyFormat = "plain";
    const choices = ["system","light","dark","mono"];
    function saveAppearance() {
        try {
            localStorage.setItem("kalker.theme", theme);
            localStorage.setItem("kalker.angle", angleUnit);
        } catch { /* settings apply for the current session */ }
    }
    const languageKey = "kalker.interfaceLanguage";
    const baseKey = "kalker.numberBase";
    onMount(() => {
        let saved: string | null = null;
        try {
            const storedTheme = localStorage.getItem("kalker.theme");
            if (storedTheme && choices.includes(storedTheme)) theme = storedTheme;
            angleUnit = localStorage.getItem("kalker.angle") === "deg" ? "deg" : "rad";
            saved = localStorage.getItem(languageKey);
            const storedBase = Number(localStorage.getItem(baseKey));
            if (Number.isInteger(storedBase) && storedBase >= 2 && storedBase <= 36) currentBase=storedBase;
        } catch { /* storage may be disabled */ }
        language = normalizeLanguage(saved ?? navigator.language);
    });

    function chooseLanguage(tag: string) {
        language = normalizeLanguage(tag);
        try { localStorage.setItem(languageKey, language); } catch { /* session choice still works */ }
    }
    function chooseBase(base: number) {
        currentBase=base;
        try { localStorage.setItem(baseKey,String(base)); } catch { /* session choice still works */ }
    }
    function saveLanguage(event: Event) {
        chooseLanguage((event.currentTarget as HTMLSelectElement).value);
    }
    let lastDisplay: MathResult | undefined;
    let notice = "";
    let settingsFile: HTMLInputElement;
    let busy = false;
    let destroyed = false;
    onDestroy(() => {
        destroyed = true;
        engine.dispose();
    });

    async function copyResult() {
        if (!lastDisplay) return;
        try {
            await navigator.clipboard.writeText(copyPayload(lastDisplay, copyFormat));
            notice = text(language, "Copied.", "Скопировано.");
        } catch {
            notice = text(language, "Clipboard unavailable. Select the result to copy it.", "Буфер обмена недоступен. Выдели результат и скопируй вручную.");
        }
    }

    function downloadConfig() {
        const url = URL.createObjectURL(new Blob([exportPreferences(language, currentBase, angleUnit)], { type: "text/plain;charset=utf-8" }));
        const link = document.createElement("a");
        link.href = url;
        link.download = "kalker-config.toml";
        link.click();
        setTimeout(() => URL.revokeObjectURL(url), 1000);
    }

    async function uploadConfig() {
        const file = settingsFile?.files?.[0];
        if (!file) return;
        try {
            if (file.size > 65536) throw new Error("size");
            const stored = importPreferences(await file.text());
            if (stored.language) chooseLanguage(stored.language);
            if (stored.base !== undefined) chooseBase(stored.base);
            if (stored.angleUnit !== undefined) { angleUnit = stored.angleUnit; saveAppearance(); }
            notice = text(language, "Loaded shared settings.", "Совместимые настройки загружены.");
        } catch {
            notice = text(language, "Invalid config: expected top-level language or base settings.", "Не удалось прочитать конфиг. Нужен язык или основание в начале файла.");
        } finally {
            settingsFile.value = "";
        }
    }

    function setCaret(pos: number) {
        inputElement.setSelectionRange(pos, pos);
    }

    function hasUnevenAmountOfBrackets(
        input: string,
        openChar: string,
        closedChar: string
    ): boolean {
        let openCount = 0;
        let closedCount = 0;
        for (const char of input) {
            if (char == openChar) openCount++;
            if (char == closedChar) closedCount++;
        }

        return openCount > closedCount;
    }

    async function handleKeyDown(event: KeyboardEvent) {
        if (event.isComposing) return;
        if (event.key === "Escape" && busy) {
            event.preventDefault();
            engine.cancel();
            return;
        }
        if (event.key === "ArrowUp" || event.key === "ArrowDown") {
            if (inputText.includes("\n") || history.length === 0) return;
            event.preventDefault();
            if (selectedLineOffset === 0) draft = inputText;
            const change = event.key === "ArrowUp" ? 1 : -1;
            selectedLineOffset = Math.min(history.length, Math.max(0, selectedLineOffset + change));
            inputText = selectedLineOffset ? history[history.length - selectedLineOffset] : draft;
            await tick();
            setCaret(inputText.length);
            return;
        }
        if (event.key !== "Enter" || event.shiftKey) return;
        if (busy) {
            event.preventDefault();
            return;
        }

        if ([["{", "}"], ["[", "]"], ["(", ")"]].some(([open, close]) =>
            hasUnevenAmountOfBrackets(inputText, open, close)
        )) return;

        event.preventDefault();
        const input = inputText;
        const command = input.trim();
        if (!command) return;

        history = [...history, input];
        selectedLineOffset = 0;
        draft = "";
        inputText = "";

        if (command === "clear") {
            outputLines = [];
            return;
        }

        const submitted: OutputLine = { text: input, kind: "input" };
        outputLines = [...outputLines, submitted];
        let output: OutputLine | undefined;
        const radix = baseCommand(input);
        const languageCommand = /^:lang(?:\s+(.*))?$/u.exec(command);
        if (languageCommand) {
            const tag = languageCommand[1]?.trim().toLowerCase();
            if (tag === "ru" || tag === "en") {
                chooseLanguage(tag);
                output = { text: text(language, "Interface language: English.", "Язык интерфейса: русский."), kind: "help" };
            } else {
                output = { text: text(language, "Use :lang ru or :lang en.", "Используй :lang ru или :lang en."), kind: "error" };
            }
        } else if (radix === null) {
            output = { text: text(language, "Invalid base. Use an integer between 2 and 36.", "Основание системы счисления должно быть целым числом от 2 до 36."), kind: "error" };
        } else if (radix !== undefined) {
            chooseBase(radix);
        } else {
            busy = true;
            try {
                const response = await engine.evaluate(input, currentBase, language, angleUnit) as string | MathResult | undefined;
                if (typeof response === "string") {
                    output = {text: response, kind: "help"};
                } else if (response?.kind === "math") {
                    output = {text: response.value, status: response.status, kind: "result"};
                    lastDisplay = response;
                }
            } catch (error) {
                output = { text: error instanceof Error ? error.message : String(error), kind: "error" };
            } finally {
                busy = false;
            }
        }
        if (destroyed) return;
        if (output) outputLines = [...outputLines, output];
        await tick();
        if (outputElement) outputElement.scrollTop = outputElement.scrollHeight;
    }

    function handleButtonClick(event: Event) {
        const target = event.target as HTMLElement;
        target.blur();
        insertText(target.textContent);
    }

    function handleArrowClick(left: boolean) {
        if (!inputElement) return;
        const length = inputElement.value.length;
        const selection = inputElement.selectionEnd + (left ? -1 : 1);
        setCaret(Math.min(Math.max(selection, 0), length));
        inputElement.focus({ preventScroll: true });
    }

    function insertText(input: string) {
        if (!inputElement) return;
        let offset = 0;
        if (input == "(") {
            input += ")";
            offset = -1;
        } else if (input == "=") {
            input = " = ";
        } else if (input == "∑") {
            input += "()";
            offset = -1;
        } else if (input == "∫") {
            input += "()";
            offset = -1;
        } else if (input == "⌊") {
            input += "⌋";
            offset = -1;
        } else if (input == "⌈") {
            input += "⌉";
            offset = -1;
        } else if (input == ",") {
            input = ", ";
        }

        inputElement.setRangeText(
            input,
            inputElement.selectionStart,
            inputElement.selectionEnd,
            "end"
        );
        inputText = inputElement.value;
        setCaret(inputElement.selectionStart + offset);
        inputElement.focus({ preventScroll: true });
    }

    function handleLoad(element: HTMLElement) {
        if (autofocus) element.focus();
    }

</script>

<div class="calculator" lang={language} data-theme={theme}>
    <label class="language-switch">
        {text(language, "Language", "Язык")}
        <select bind:value={language} on:change={saveLanguage}>
            <option value="en" lang="en">English</option>
            <option value="ru" lang="ru">Русский</option>
        </select>
    </label>
    <div class="utility-bar">
        <label>{text(language,"Theme","Тема")}
            <select bind:value={theme} on:change={saveAppearance}>
                <option value="system">{text(language,"System","Системная")}</option>
                <option value="light">{text(language,"Light","Светлая")}</option>
                <option value="dark">{text(language,"Dark","Тёмная")}</option>
                <option value="mono">{text(language,"Monochrome","Монохромная")}</option>
            </select>
        </label>
        <label>{text(language,"Angles","Углы")}
            <select bind:value={angleUnit} on:change={saveAppearance}><option value="rad">rad</option><option value="deg">deg</option></select>
        </label>
        <label>{text(language,"Copy as","Копировать как")}
            <select bind:value={copyFormat}><option value="plain">{text(language,"Plain text","Текст")}</option><option value="latex">LaTeX</option><option value="markdown">Markdown</option></select>
        </label>
        <button type="button" disabled={!lastDisplay} on:click={copyResult}>{text(language, "Copy result", "Копировать результат")}</button>
        <button type="button" on:click={downloadConfig}>{text(language, "Export settings", "Экспорт настроек")}</button>
        <button type="button" on:click={() => settingsFile.click()}>{text(language, "Import settings", "Импорт настроек")}</button>
        <input type="file" accept=".toml,text/plain" hidden bind:this={settingsFile} on:change={uploadConfig} />
        {#if notice}<span role="status">{notice}</span>{/if}
    </div>
    <p class="precision-note">
        {text(language,
            "Web and mobile: 64-bit floats (about 15–16 significant digits). The desktop CLI supports adjustable precision, but some special functions use double precision on all platforms.",
            "Веб и мобильная версия: 64-битные числа (около 15–16 значащих цифр). В терминале точность настраивается, но некоторые специальные функции везде ограничены двойной точностью.")}
    </p>
    <section class="output" bind:this={outputElement}>
        <slot />
        <console-line><span>{text(language, "Type help for instructions.", "Введи help для справки.")}</span></console-line>
        {#each outputLines as line}
            <console-line byuser={line.kind === "input"}>
                {#if line.status}
                    <span class="result-badge">{line.status === "exact" ? text(language,"Exact","Точно") : line.status === "approximate" ? text(language,"Approximate","Приближённо") : text(language,"Exactness unknown","Точность неизвестна")}</span>
                {/if}
                {#if line.kind === "input"}
                    <span style="color: {promptcolor}">&gt;&gt; </span>
                {/if}
                {#if line.kind === "help"}
                    <span class="value" style="color: {linkcolor}">{line.text}</span>
                {:else if line.kind === "error"}
                    <span class="value" style="color: {errorcolor}">{line.text}</span>
                {:else}
                    <span class="value">{#each tokenize(line.text) as token}<span
                        style="color: {token.kind === 'identifier' ? identifiercolor : token.kind === 'operator' ? operatorcolor : 'inherit'}">{token.text}</span>{/each}</span>
                {/if}
            </console-line>
        {/each}
    </section>
    <section class="input-area">
        <span class="prompt" style="color: {promptcolor}">&gt;&gt;&nbsp;</span>
        <div class="input-field-wrapper">
            <div class="highlighted-text" aria-hidden="true">
                {#if !inputText}<span class="placeholder">{hinttext}</span>{:else}{#each tokenize(inputText) as token}<span
                    style="color: {token.kind === 'identifier' ? identifiercolor : token.kind === 'operator' ? operatorcolor : 'inherit'}">{token.text}</span>{/each}{inputText.endsWith("\n") ? "\u200b" : ""}{/if}
            </div>
            <textarea
                class="input"
                placeholder={hinttext}
                aria-label={text(language, "Calculator input", "Поле ввода калькулятора")}
                autocomplete="off"
                autocorrect="off"
                autocapitalize="off"
                spellcheck="false"
                use:handleLoad
                bind:this={inputElement}
                bind:value={inputText}
                on:keydown={handleKeyDown}
            />
        </div>
    </section>
    {#if busy}
        <div class="calculation-status" role="status">
            {text(language, "Calculating…", "Вычисляю…")} <button on:click={() => engine.cancel()}>{text(language, "Cancel", "Отменить")}</button>
        </div>
    {/if}
    {#if buttonpanel}
        <section class="button-panel">
            <button
                class="arrow left"
                on:click={() => handleArrowClick(true)}>←</button
            >
            {#each buttonRowValues as value}
                <button on:click={handleButtonClick}>{value}</button>
            {/each}
            <button
                class="arrow right"
                on:click={() => handleArrowClick(false)}>→</button
            >
            {#if numberrow}
                {#each numberRowValues as value}
                    <button on:click={handleButtonClick}>{value}</button>
                {/each}
            {/if}
        </section>
    {/if}
</div>

<style lang="scss">
    .calculator[data-theme="dark"] { background: #17191f; color: #f0f3f8; color-scheme: dark; }
    .calculator[data-theme="light"] { background: #fff; color: #17191f; color-scheme: light; }
    .calculator[data-theme="mono"] { filter: grayscale(1); }
    .result-badge { border: 1px solid currentColor; border-radius: 0.3rem; padding: 0 0.25rem; margin-right: 0.4rem; font-size: 0.75em; }
    .calculator {
        display: flex;
        flex-direction: column;
        width: 100%;
        height: 100%;
        box-sizing: border-box;
        background-color: inherit;
        color: inherit;

        .output {
            display: flex;
            flex-grow: 1;
            flex-direction: column;
            background-color: inherit;
            padding: 10px;
            padding-bottom: 0;
            box-sizing: border-box;
            font-size: 1.4em;
            overflow: auto;
        }

        .output > :first-child {
            margin-top: auto;
        }

        .input-area {
            display: flex;
            background-color: inherit;
            display: flex;
            padding-left: 10px;
            font-size: 1.4em;
            padding-bottom: 10px;
            box-sizing: border-box;
        }

        .placeholder {
            color: gray;
        }

        .prompt {
            background-color: inherit;
        }

        .input-field-wrapper {
            position: relative;
            width: 100%;
        }

        .value, .highlighted-text {
            white-space: pre-wrap;
            overflow-wrap: anywhere;
        }

        .highlighted-text {
            display: inline-block;
            width: 100%;
            color: white;
            word-wrap: anywhere;
            line-height: 1;
            z-index: 1;
        }

        .input {
            display: inline-block;
            position: absolute;
            top: 0;
            left: 0;
            height: 100%;
            width: 100%;
            border: 0;
            box-sizing: border-box;
            padding: 0;
            font-size: inherit;
            font-family: inherit;

            line-height: 1;
            overflow: hidden;
            cursor: text;
            color: transparent;
            background: transparent;
            caret-color: white;
            resize: none;
            z-index: 2;
            word-wrap: anywhere;

            &:focus {
                outline: none;
            }
        }

        .precision-note {
            margin: 0;
            padding: 6px 10px 0;
            font-size: 0.8em;
        }

        .calculation-status {
            padding: 0 10px 10px;
        }

        .button-panel {
            display: grid;
            grid-template-columns: repeat(10, auto);
            grid-template-rows: repeat(3, auto);
        }

        .button-panel {
            width: 100%;

            button {
                $margin: 4px;
                margin-right: $margin;
                margin-bottom: $margin;
                position: relative;
                border: 0;
                padding: 2.5vw;
                font-size: 6.5vw;
                line-height: 1.2;
                background-color: inherit;
                font-family: inherit;
                color: inherit;
                cursor: pointer;
            }

            @media screen and (min-width: 768px) {
                button {
                    padding: 12px;
                    font-size: 1.4em;
                }
            }

            button:after {
                content: "";
                position: absolute;
                left: 0px;
                top: 0px;
                right: 0px;
                bottom: 0px;
                background-color: rgba(0, 0, 0, 0.2);
            }

            button:last-child {
                margin-right: 0;
            }
        }

        .arrow.left {
            grid-area: 1 / 1 / span 2 / 1;
        }

        .arrow.right {
            margin-right: 0;
            grid-area: 1 / 10 / span 2 / 10;
        }
    }
</style>
