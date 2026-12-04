'use strict';

const { src, dest, watch, series } = require('gulp');
const sass = require('gulp-dart-sass');
const { existsSync, rmSync } = require('fs');

function cleanDist(done) {
    rmSync('./www/dist', { recursive: true, force: true });
    done();
}

function styles() {
    return src('./www/style/**/*.sass')
        .pipe(sass())
        .pipe(dest('./www/dist'));
}

function copyKalkComponent() {
    if (!existsSync('../web/public/build/bundle.js')) {
        throw new Error('Missing local web bundle; run npm run build from mobile/.');
    }
    return src('../web/public/build/*').pipe(dest('./www/dist/'));
}

exports.watch = () => watch('./www/style/**/*.sass', styles);
exports.default = series(cleanDist, styles, copyKalkComponent);
