const path = require("node:path");
const { createHash } = require("node:crypto");
const { readFileSync } = require("node:fs");
const MiniCssExtractPlugin = require("mini-css-extract-plugin");
const preprocess = require("svelte-preprocess");

const production = process.env.NODE_ENV === "production";
class OfflineAssets {
    apply(compiler) {
        compiler.hooks.thisCompilation.tap("KalkerOffline", compilation => {
            compilation.hooks.processAssets.tap({
                name: "KalkerOffline",
                stage: compiler.webpack.Compilation.PROCESS_ASSETS_STAGE_SUMMARIZE,
            }, assets => {
                const list = Object.keys(assets).filter(name => /\.(?:js|css|wasm)$/u.test(name)).sort();
                const hash = createHash("sha256");
                for (const name of list) hash.update(name).update(assets[name].buffer());
                // Shell-only changes must create a new worker generation too.
                for (const name of ["index.html", "offline-register.js", "sw.js", "favicon.png"]) {
                    const file = path.resolve(__dirname, "public", name);
                    compilation.fileDependencies.add(file);
                    hash.update(name).update(readFileSync(file));
                }
                const tag = hash.digest("hex").slice(0, 20);
                const code = `self.KALKER_OFFLINE = ${JSON.stringify({ tag, list })};
`;
                compilation.emitAsset("offline-assets.js", new compiler.webpack.sources.RawSource(code));
            });
        });
    }
}
module.exports = {
    mode: production ? "production" : "development",
    entry: { bundle: { import: "./src/main.ts", library: { name: "kalkComponent", type: "window" } } },
    resolve: {
        extensions: [".mjs", ".js", ".ts", ".svelte"],
        mainFields: ["svelte", "browser", "module", "main"],
        conditionNames: ["svelte", "browser", "import", "..."],
    },
    output: {
        publicPath: "auto",
        path: path.resolve(__dirname, "public/build"),
        filename: "[name].js",
        chunkFilename: "[name].[contenthash].js",
        assetModuleFilename: "[name].[contenthash][ext]",
        clean: production,
    },
    module: {
        rules: [
            {
                test: /\.svelte$/,
                use: {
                    loader: "svelte-loader",
                    options: {
                        compilerOptions: { customElement: true, dev: !production },
                        preprocess: preprocess({ scss: true }),
                        emitCss: production,
                    },
                },
            },
            { test: /\.css$/, use: [MiniCssExtractPlugin.loader, "css-loader"] },
            { test: /\.ts$/, loader: "ts-loader", exclude: /node_modules/ },
            // Let the browser instantiate the local wasm-bindgen resource.
            { test: /\.wasm$/, type: "asset/resource" },
        ],
    },
    devServer: {
        static: path.resolve(__dirname, "public"),
        devMiddleware: { publicPath: "/build/" },
        hot: false,
    },
    plugins: [new MiniCssExtractPlugin({ filename: "[name].css" }), ...(production ? [new OfflineAssets()] : [])],
    devtool: production ? false : "source-map",
};
