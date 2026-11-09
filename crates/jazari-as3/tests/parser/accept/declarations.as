import flash.display.MovieClip;
import flash.utils.Timer;

var score:int;
var total:Number = 0, rounds:uint = 3;
var player:String = "guest";
var done:Boolean;
var anything:*;
var nothing = null;
const MAX_SCORE:int = 100;
const LABELS:Array = ["start", "middle", "end"];

var steps:Vector.<int> = new Vector.<int>();
var grid:Vector.<Vector.<String>> = new Vector.<Vector.<String>>(3, true);
var primes:Vector.<int> = new <int>[2, 3, 5, 7];
var shapes:Vector.<MovieClip> = Vector.<MovieClip>([]);
var halves:Vector.<Number>=new Vector.<Number>;

function addPoints(amount:int = 1, ...bonuses):int {
	score += amount;
	for (var i:int = 0; i < bonuses.length; i++) {
		score += int(bonuses[i]);
	}
	return score;
}

function describe(label:String, value:* = undefined, flag:Boolean = false):String
{
	var text:String = label + ": " + String(value);
	return flag ? text.toUpperCase() : text;
}

var square:Function = function (n:Number):Number { return n * n; };
var named = function twice(n) { return n * 2; };

function outer():void {
	function inner():void {
		trace("inner");
	}
	inner();
}

var timer:Timer = new Timer(1000, 5);
var clip:MovieClip = new MovieClip;
var copy:Object = new Object();
var point = new flash.geom.Point(1, 2);
var date:Date = new Date(2016, 4, 9);
