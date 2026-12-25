# Fly

The **Live** view has the horizon, the actions and the messages on the left, the map in the middle and the values on the right.

![The Live view while a simulated multicopter flies a mission](images/live.webp)

> The app was flown only in the simulator so far. Make your first flights with it over open ground, with the RC transmitter in your hands.

## Before take-off

- **Sensors → Health** says **Ready to arm**.
- GPS has a 3D fix, and home (**H** on the map) is where you stand.
- The battery is full, and its failsafe is set.
- The radio transmitter is on, and you know which switch gives you back control.
- Nobody is near the vehicle.

## Actions

| Action | What it does |
|---|---|
| **Arm / Disarm** | Asks first. The motors can start to spin. ArduPilot only disarms a vehicle that has landed. |
| **Takeoff** | Climbs to the altitude you enter; a plane climbs to its parameter `TKOFF_ALT`. Only while armed. Hold the button. |
| **Land** | Multicopters and QuadPlanes: lands where the vehicle is. |
| **Hold** | Rovers and boats: stops and holds the position. With a multicopter, use **LOITER**. |
| **RTL** | Goes back to the launch place. A multicopter then lands. A plane circles there, unless it is set up to land (`RTL_AUTOLAND`). A rover stops. |
| **Start mission** | Starts the mission on the vehicle. Only while armed. Hold the button. Add it with the slider icon. |
| **AUTO** and other modes | Switches the flight mode. AUTO flies the mission. |
| **Hold: E-stop** | See below. |

Flight modes, **Land**, **RTL** and **Fly here** are sent at once, with one tap.

**Fly here:** press the right mouse button on the map, or press and hold with a finger. A normal click never moves the vehicle.

If the vehicle refuses a command, the app says so and gives the reason. ArduPilot's own explanation is often under **Messages**.

### Emergency stop

> **The emergency stop turns the motors off at once, also in the air. A multicopter falls.** Use it when a crash is the better outcome, for example when the vehicle flies towards people.

Hold the button for 1.5 s. **The app then stops the motors without asking again.** If you let go earlier, nothing is sent. To end a flight in a normal way use **Land** or **RTL**; a plane lands as you planned it, or by hand.

## Values and colours

- Green, orange and red show how good a value is.
- Greyed out means the value is old. **LINK LOST** means the vehicle isn't heard: what you see is the last known state, not the present one. What the vehicle does then is up to its failsafe.

The slider icon at the top of the actions and values lets you choose and reorder them. Each vehicle type keeps its own set.

While QuickTune is on, a panel below the values shows [how the tune goes](first-setup.md#the-panel-in-live).

## Map

The button at the top right of the map changes the layer: OpenStreetMap, satellite pictures, the offline map, your own source or none. The one below it follows the vehicle.

- **OpenStreetMap** is the standard street map.
- **Sentinel-2** is satellite imagery of the whole world from 2016, about 10 m per pixel. Single trees or wires don't show.
- **Offline map** has streets, buildings, water and names, without internet.
- **Your own source** is any address of map tiles, with your own key: **Settings → Preferences → Map**.
- **Plain** shows no map and loads nothing.

Places you have looked at stay on the computer and also show without a connection. OpenStreetMap doesn't allow downloading its tiles in advance; use the offline map for that.

### Maps without internet

A world overview comes with the app. Download the place you fly **before you leave**:

1. **Settings → Preferences → Map → Download an area**.
2. Move and zoom the map until the place is inside the frame. The size shows at once.
3. Give it a name and press **Download**.

At the field, choose the layer **Offline map**. Under the other layers it also fills the places that have no tiles.
