import {test} from 'node:test';
import assert from 'node:assert/strict';
import {exportPreferences,importPreferences} from '../src/shared-settings.mjs';
test('web settings round-trip the common top-level CLI preferences',()=>{
    assert.deepEqual(importPreferences(exportPreferences('ru',16)),{language:'ru',base:16});
    assert.deepEqual(importPreferences('digits = 30\nlanguage = "en"\n[profiles.x]\nbase = 2'),{language:'en'});
    assert.deepEqual(importPreferences("language = 'ru-RU'\nbase = +1_6"),{language:"ru",base:16});
    assert.throws(()=>importPreferences('base = 37'));
    assert.throws(()=>importPreferences('language = "en"\nlanguage = "ru"'));
});
