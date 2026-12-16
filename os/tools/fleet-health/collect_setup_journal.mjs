#!/usr/bin/env node
import {isMain,runCLI} from './journal_source.mjs';
import {createSetupReducer} from './setup_journal.mjs';
if(isMain(import.meta.url))runCLI('setup',createSetupReducer);
