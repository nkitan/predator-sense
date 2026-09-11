// SPDX-License-Identifier: GPL-2.0
/* PH16-72 chassis lighting, from AcerECLightbarController.dll.
 * Separate from acer-wmi: no EC register access, fan or power operations.
 * Sysfs input: lightbar = brightness(0..10) + seven RRGGBB colors;
 * base_logo = brightness + RRGGBB; lightbar_mode = mode speed brightness.
 */
#include <linux/acpi.h>
#include <linux/dmi.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/platform_device.h>
#include <linux/slab.h>
#include <linux/unaligned.h>

#define GAMING_GUID "7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56"
static DEFINE_MUTEX(lighting_lock);
static struct platform_device *lighting_device;

static int gaming_call(u32 method, void *data, size_t len, u8 *reply, size_t *reply_len)
{
	struct acpi_buffer input = { len, data };
	struct acpi_buffer output = { ACPI_ALLOCATE_BUFFER, NULL };
	union acpi_object *obj;
	acpi_status status;
	int ret = -EIO;

	status = wmi_evaluate_method(GAMING_GUID, 0, method, &input, &output);
	obj = output.pointer;
	if (ACPI_FAILURE(status) || !obj)
		goto out;
	if (reply) {
		if (obj->type == ACPI_TYPE_BUFFER && obj->buffer.length <= *reply_len &&
		    obj->buffer.length > 0 && obj->buffer.pointer[0] == 0) {
			*reply_len = obj->buffer.length;
			memcpy(reply, obj->buffer.pointer, *reply_len);
			ret = 0;
		}
	} else if (obj->type == ACPI_TYPE_INTEGER) {
		ret = obj->integer.value == 0 ? 0 : -EIO;
	} else if (obj->type == ACPI_TYPE_BUFFER && obj->buffer.length >= 4) {
		ret = get_unaligned_le32(obj->buffer.pointer) == 0 ? 0 : -EIO;
	}
out:
	kfree(obj);
	return ret;
}

static u32 current_lightbar_colors[7];
static unsigned int current_lightbar_brightness = 9;
static unsigned int current_lightbar_mode = 0;
static unsigned int current_lightbar_speed = 5;
static u32 current_base_logo_color;
static unsigned int current_base_logo_brightness = 9;

static int set_rear_enabled(const u32 *colors)
{
	u8 reply[16], input[16] = { 0x10 };
	u32 query = 0;
	size_t len = sizeof(reply);
	unsigned int i, mask = 0;

	/* If query succeeds and layout is 16 bytes, check interleaved zone support */
	if (gaming_call(4, &query, sizeof(query), reply, &len) == 0 && len == 16) {
		for (i = 0; i < 7; i++) {
			int byte_idx = 12 + (i % 2);
			int bit_shift = (i / 2) * 2;
			if (((reply[byte_idx] >> bit_shift) & 3) == 3)
				return -EOPNOTSUPP;
		}
	}

	memset(input + 6, 0xff, 8); /* Leave front/left/right untouched. */
	for (i = 0; i < 7; i++) {
		if (!colors || colors[i])
			mask |= 1 << (2 * i);
	}
	/* Preserve the unused eighth zone with the firmware's 'unchanged' value. */
	mask |= 3 << 14;
	put_unaligned_le16(mask, input + 12);
	return gaming_call(2, input, sizeof(input), NULL, NULL);
}

static int rear_mode(unsigned int mode, unsigned int speed, unsigned int brightness)
{
	u8 input[16] = { (u8)mode, (u8)speed, (u8)(brightness * 10), 0, 0, 0, 0, 0, 3, 2 };
	return gaming_call(20, input, sizeof(input), NULL, NULL);
}

static ssize_t lightbar_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	return scnprintf(buf, PAGE_SIZE, "%u %06x %06x %06x %06x %06x %06x %06x\n",
			 current_lightbar_brightness,
			 current_lightbar_colors[0], current_lightbar_colors[1],
			 current_lightbar_colors[2], current_lightbar_colors[3],
			 current_lightbar_colors[4], current_lightbar_colors[5],
			 current_lightbar_colors[6]);
}

static ssize_t lightbar_store(struct device *dev, struct device_attribute *attr,
			     const char *buf, size_t count)
{
	u32 colors[7];
	unsigned int brightness, i;
	char extra;
	int ret, n;

	n = sscanf(buf, "%u %x %x %x %x %x %x %x %c", &brightness,
		   &colors[0], &colors[1], &colors[2], &colors[3], &colors[4],
		   &colors[5], &colors[6], &extra);
	if (n == 8) {
		if (brightness > 10)
			return -EINVAL;
	} else {
		n = sscanf(buf, "%x %x %x %x %x %x %x %c",
			   &colors[0], &colors[1], &colors[2], &colors[3],
			   &colors[4], &colors[5], &colors[6], &extra);
		if (n != 7)
			return -EINVAL;
		brightness = current_lightbar_brightness;
	}
	for (i = 0; i < 7; i++)
		if (colors[i] > 0xffffff)
			return -EINVAL;
	mutex_lock(&lighting_lock);
	ret = set_rear_enabled(colors);
	if (!ret)
		ret = rear_mode(0, 0, brightness);
	for (i = 0; !ret && i < 7; i++) {
		u8 input[8] = {
			0,
			(u8)(colors[i] & 0xff),         /* Blue */
			(u8)((colors[i] >> 8) & 0xff),  /* Green */
			(u8)((colors[i] >> 16) & 0xff), /* Red */
			8,
			(u8)(1 << i),                   /* Zone bit: 0x01..0x40 */
			0,
			0
		};
		ret = gaming_call(6, input, sizeof(input), NULL, NULL);
	}
	if (!ret) {
		current_lightbar_brightness = brightness;
		for (i = 0; i < 7; i++)
			current_lightbar_colors[i] = colors[i];
	}
	mutex_unlock(&lighting_lock);
	return ret ? ret : count;
}

static ssize_t lightbar_mode_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	return scnprintf(buf, PAGE_SIZE, "%u %u %u\n",
			 current_lightbar_mode, current_lightbar_speed,
			 current_lightbar_brightness);
}

static ssize_t lightbar_mode_store(struct device *dev, struct device_attribute *attr,
				  const char *buf, size_t count)
{
	unsigned int mode, speed, brightness;
	char extra;
	int ret, n;

	n = sscanf(buf, "%u %u %u %c", &mode, &speed, &brightness, &extra);
	if (n == 3) {
		if (brightness > 10)
			return -EINVAL;
	} else {
		n = sscanf(buf, "%u %u %c", &mode, &speed, &extra);
		if (n != 2)
			return -EINVAL;
		brightness = current_lightbar_brightness;
	}
	if (mode > 4 || speed < 1 || speed > 9)
		return -EINVAL;
	mutex_lock(&lighting_lock);
	ret = set_rear_enabled(NULL);
	if (!ret)
		ret = rear_mode(mode, speed, brightness);
	if (!ret) {
		current_lightbar_mode = mode;
		current_lightbar_speed = speed;
		current_lightbar_brightness = brightness;
	}
	mutex_unlock(&lighting_lock);
	return ret ? ret : count;
}

static ssize_t base_logo_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	return scnprintf(buf, PAGE_SIZE, "%u %06x\n",
			 current_base_logo_brightness, current_base_logo_color);
}

static ssize_t base_logo_store(struct device *dev, struct device_attribute *attr,
			      const char *buf, size_t count)
{
	unsigned int brightness, color;
	u8 input[8], behavior[8] = { 1, 0, 1, 0, 0, 0, 0, 0 };
	char extra;
	int ret, n;

	n = sscanf(buf, "%u %x %c", &brightness, &color, &extra);
	if (n == 2) {
		if (brightness > 10 || color > 0xffffff)
			return -EINVAL;
	} else {
		n = sscanf(buf, "%x %c", &color, &extra);
		if (n != 1 || color > 0xffffff)
			return -EINVAL;
		brightness = current_base_logo_brightness;
	}
	memset(input, 0, sizeof(input));
	input[0] = 1;
	input[1] = (u8)((color >> 16) & 0xff); /* Red */
	input[2] = (u8)((color >> 8) & 0xff);  /* Green */
	input[3] = (u8)(color & 0xff);         /* Blue */
	input[4] = (u8)(brightness * 10);
	mutex_lock(&lighting_lock);
	ret = gaming_call(12, input, sizeof(input), NULL, NULL);
	if (!ret)
		ret = gaming_call(10, behavior, sizeof(behavior), NULL, NULL);
	if (!ret) {
		current_base_logo_brightness = brightness;
		current_base_logo_color = color;
	}
	mutex_unlock(&lighting_lock);
	return ret ? ret : count;
}

static struct device_attribute dev_attr_lightbar = __ATTR(lightbar, 0664, lightbar_show, lightbar_store);
static struct device_attribute dev_attr_lightbar_mode = __ATTR(lightbar_mode, 0664, lightbar_mode_show, lightbar_mode_store);
static struct device_attribute dev_attr_base_logo = __ATTR(base_logo, 0664, base_logo_show, base_logo_store);

static struct attribute *lighting_attrs[] = {
	&dev_attr_lightbar.attr, &dev_attr_lightbar_mode.attr,
	&dev_attr_base_logo.attr, NULL
};
ATTRIBUTE_GROUPS(lighting);

static int __init lighting_init(void)
{
	int ret;

	if (!dmi_match(DMI_SYS_VENDOR, "Acer") ||
	    !dmi_match(DMI_PRODUCT_NAME, "Predator PH16-72") || !wmi_has_guid(GAMING_GUID))
		return -ENODEV;
	lighting_device = platform_device_register_simple("predator-lighting", -1, NULL, 0);
	if (IS_ERR(lighting_device))
		return PTR_ERR(lighting_device);
	ret = sysfs_create_groups(&lighting_device->dev.kobj, lighting_groups);
	if (ret)
		platform_device_unregister(lighting_device);
	return ret;
}

static void __exit lighting_exit(void)
{
	sysfs_remove_groups(&lighting_device->dev.kobj, lighting_groups);
	platform_device_unregister(lighting_device);
}
module_init(lighting_init);
module_exit(lighting_exit);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("Acer Predator PH16-72 EC rear lightbar and base logo");
