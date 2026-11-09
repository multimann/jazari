import flash.net.navigateToURL;
import flash.net.URLRequest;
import flash.events.*;

/* Open a web page
   The page opens in a new browser window.
*/
siteBtn.addEventListener(MouseEvent.CLICK, openSite);
function openSite(event:MouseEvent):void {
	navigateToURL(new URLRequest("https://example.org/lesson"), "_blank");
}

helpBtn.addEventListener(MouseEvent.CLICK, openHelp);
function openHelp(event:MouseEvent):void {
	var request:URLRequest = new URLRequest("https://example.org/help?page=" + 3);
	navigateToURL(request);
}

// Show, hide, move and fade.
hint_mc.visible = false;
showBtn.addEventListener(MouseEvent.CLICK, showHint);
function showHint(e:MouseEvent):void {
	hint_mc.visible = !hint_mc.visible;
	ball_mc.x -= 50;
	ball_mc.y += 12.5;
	logo_mc.alpha = 0.5;
	logo_mc.scaleX = logo_mc.scaleY = 1.25;
	wheel_mc.rotation += 45;
	e.currentTarget.visible = false;
	trace("moved to", ball_mc.x, ball_mc.y);
}

card_mc.buttonMode = true;
card_mc.mouseChildren = false;
card_mc.useHandCursor = true;
muteBtn.addEventListener(MouseEvent.MOUSE_DOWN, function (e:MouseEvent):void {
	SoundMixer.stopAll();
});
card_mc.addEventListener(MouseEvent.ROLL_OVER, lift);
card_mc.addEventListener(MouseEvent.ROLL_OUT, drop);
function lift(e:MouseEvent):void { e.target.y -= 4; }
function drop(e:MouseEvent):void { e.target.y += 4; }
card_mc.removeEventListener(MouseEvent.ROLL_OUT, drop);
