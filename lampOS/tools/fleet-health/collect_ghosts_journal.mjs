#!/usr/bin/env node
import {isMain,runCLI} from './journal_source.mjs';
import {createGhostReducer} from './ghost_journal.mjs';
if(isMain(import.meta.url))runCLI('ghosts',createGhostReducer);
