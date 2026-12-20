-- Profile picture and banner bytes. They stay local-first and sync inside the
-- profile_settings record as base64 data URLs; avatar_color remains the fallback.
ALTER TABLE profile_settings ADD COLUMN avatar_image BLOB;
ALTER TABLE profile_settings ADD COLUMN avatar_mime TEXT;
ALTER TABLE profile_settings ADD COLUMN banner_image BLOB;
ALTER TABLE profile_settings ADD COLUMN banner_mime TEXT;
