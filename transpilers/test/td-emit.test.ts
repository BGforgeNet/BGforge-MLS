import { describe, expect, it } from "vitest";
import { emit } from "./core-api";

const state = (body: string) => `function start(){${body}} begin("D",[start]);`;
describe("D emission from authored source", () => {
    it.each([
        [state('say("Hello");exit();'), "SAY ~Hello~\n    IF ~~ EXIT"],
        [state("weight(5);exit();"), "IF WEIGHT #5 ~~ start\n    SAY ~~"],
        [state('say("A");say("B");exit();'), "SAY ~A~ = ~B~"],
        ['function s(){exit();} begin("D",[s],{nonPausing:true});', "BEGIN D 1"],
        ['function s(){say("hi");} appendEarly("D",[s],{ifFileExists:true});', "APPEND_EARLY IF_FILE_EXISTS D"],
        ['extendTop("D","s",{position:2},()=>{exit();});', "EXTEND_TOP D s #2"],
        [state("say(tra(1));reply(tra(2)).exit();"), "++ @2 EXIT"],
        [state("say(tlk(1));exit();"), "SAY #1"],
        [state('say(tlkForced(1,"text"));exit();'), "SAY !1 ~text~"],
        [state('say(tra(1,{sound:"SND"}));exit();'), "SAY @1 [SND]"],
        [state("say({male:tra(1),female:tra(2)});exit();"), "SAY @1 @2"],
        [state('say(tra(1));extern("OTHER",2);'), "EXTERN OTHER 2"],
        [state('say(tra(1));copyTrans("OTHER",2,{safe:true});'), "COPY_TRANS SAFE OTHER 2"],
        [state('say(tra(1));reply(tra(2)).copyTransLate("OTHER",2);'), "COPY_TRANS_LATE OTHER 2"],
        ['chain("D","c",()=>{say("A");from("E");say("B");exit();});', "CHAIN\nD c"],
        ['interjectCopyTrans2("D","s","g",()=>{say("E",tra(1));});', "INTERJECT_COPY_TRANS2 D s g"],
        ['alterTrans("D",[1],[0],{trigger:false,reply:tra(1)});', "ALTER_TRANS D\nBEGIN 1 END\nBEGIN 0 END"],
        ['addStateTrigger("D",[1],Dead("foo"));', "ADD_STATE_TRIGGER D 1"],
        ['addTransTrigger("D",[1],Dead("foo"));', "ADD_TRANS_TRIGGER D 1"],
        ['addTransAction("D",[1],[0],Foo());', "ADD_TRANS_ACTION D BEGIN 1 END BEGIN 0 END"],
        ['replaceTransTrigger("D",[1],[0],"old","new");', "REPLACE_TRANS_TRIGGER D BEGIN 1 END BEGIN 0 END"],
        ['replaceTransAction("D",[1],[0],"old","new");', "REPLACE_TRANS_ACTION D BEGIN 1 END BEGIN 0 END"],
        ['replaceTriggerText(["D"],"old","new");', "REPLACE_TRIGGER_TEXT D ~old~ ~new~"],
        ['replaceActionText(["D"],"old","new");', "REPLACE_ACTION_TEXT D ~old~ ~new~"],
        ['setWeight("D",1,2);', "SET_WEIGHT D 1 #2"],
        ['replaceSay("D",1,tra(2));', "REPLACE_SAY D 1 @2"],
        ['replaceStateTrigger("D",[1,2],Dead("foo"));', 'REPLACE_STATE_TRIGGER D 1 ~Dead("foo")~ 2'],
        ['replace("D",{1:function s(){say("A");}});', "APPEND D\n    IF ~~ 1"],
    ])("emits %s", (source, expected) => {
        expect(emit("td", source)).toContain(expected);
    });
});

describe("delimiters in authored text", () => {
    it.each([
        state('say("a~b");exit();'),
        state('if(Dead("a~b")){exit();}'),
        state('say(tra(1));reply("a~b").exit();'),
        state('say(tra(1));reply(tra(2)).action(Foo("a~b")).exit();'),
        'chain("D","c",()=>{say("a~b");exit();});',
        'interject("D","s","g",()=>{say("E","a~b");},"D","next");',
        'addStateTrigger("D",[1],Dead("a~b"));',
        'addTransTrigger("D",[1],Dead("a~b"));',
        'addTransAction("D",[1],[0],Foo("a~b"));',
        'replaceTransTrigger("D",[1],[0],"old~value","new");',
        'replaceTransAction("D",[1],[0],"old","new~value");',
        'replaceTriggerText(["D"],"old~value","new");',
        'replaceActionText(["D"],"old","new~value");',
        'replaceSay("D",1,"a~b");',
        'replaceStateTrigger("D",[1],Dead("a~b"));',
        'alterTrans("D",[1],[0],{trigger:Dead("a~b")});',
        'alterTrans("D",[1],[0],{action:Foo("a~b")});',
    ])("refuses a tilde: %s", (source) => {
        expect(() => emit("td", source)).toThrow(/tilde/);
    });
});
