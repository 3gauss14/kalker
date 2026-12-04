const path = require("node:path");
const MiniCssExtractPlugin = require("mini-css-extract-plugin");
const preprocess = require("svelte-preprocess");

const production = process.env.NODE_ENV === "production";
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
    plugins: [new MiniCssExtractPlugin({ filename: "[name].css" })],
    devtool: production ? false : "source-map",
};
