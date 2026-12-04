# Kalker Web Component
![npm](https://img.shields.io/npm/v/@paddim8/kalk-component)
![license](https://img.shields.io/npm/l/@paddim8/kalk-component)

A web component built with Svelte that uses the kalk library (WebAssembly).

![preview](preview.png)

## Installation & Setup
 `npm install --save @paddim8/kalk-component`

Add the browser bundle as a script:

```html
<script type="text/javascript" src="some/path/bundle.js"></script>
```

## Usage
```html
<div class="kalk"> <!-- Apply css rules for position/size/font/etc. to this -->
    <kalk-calculator>
        <console-line>kalker</console-line>
        <console-line>
            <span class="hint">Type 'help' for instructions.</span>
        </console-line>
</kalk-calculator>
</div>
```

## Customizing
The colours in the component can be changed by using these attributes.
```html
<kalk-calculator
    hinttext="Type something..." 
    autofocus="true"
    identifiercolor="cornflowerblue"
    operatorcolor="darkorange"
    promptcolor="mediumseagreen"
    errorcolor="tomato"
    hintcolor="#9c9c9c"
    linkcolor="cornflowerblue"
    backgroundcolor="#424242" />
```
## Build this fork from source

Build the WebAssembly engine from this checkout first, then build the web UI:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-pack --version 0.13.1 --locked
wasm-pack build kalk --target web -- --locked --no-default-features
npm --prefix web ci
npm --prefix web test
npm --prefix web run build
```

Serve `web/public` over HTTP. Deploy the entire `web/public/build` directory
together: Webpack loads additional JavaScript chunks and a WebAssembly file.
The published upstream packages are not required for this source build.

The calculator runs in a dedicated Web Worker. Successful calculations keep
their variables and functions. A calculation that runs longer than five
seconds is stopped; use Cancel or Escape to stop it sooner. Stopping a
calculation also resets variables and functions, and the UI tells you when
this happens.

## Offline standalone build

Serve the full `web/public/` directory, not only its `build/` subdirectory.
The standalone HTML registers the scoped worker only on HTTPS or localhost.
After one successful load, the active worker serves a coherent cached HTML and
asset generation; updates activate when tabs using the old generation close.
An embedded `kalk-calculator` does not independently register this worker.
